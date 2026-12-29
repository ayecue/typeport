mod read;
mod validations;
mod write;

use std::cell::Cell;

use oxc_ast::ast::{BinaryOperator, Expression, Statement};
pub use read::FieldBinding;
use typecast_binary_layout::{
    BinaryLayout, Bit, FieldPlan, FieldValue, IntEncoding, LengthEncoding, TagPlan, TagWidth,
    TagWidthTransition,
};
use typecast_ts::TsRequirementBuilder;
use typedef_schema::{ImportMinorTable, Length, NumberKind, TypeRef, TypeShape};
use typedef_ts::{Parameter, RuntimeSymbol, Ts, TsTypeMapper};
pub use validations::Side;

use crate::BinaryLayoutCodec;

const WRITER: &str = "writer";
const READER: &str = "reader";
const MINOR: &str = "minor";
const ENTER_IMPORT_MINOR: &str = "enterImportMinor";
const IMPORTER_MINOR: &str = "importerMinor";
pub const ENCODE_ERROR: &str = "EncodeError";
pub const ENCODE_FAILURE: &str = "EncodeFailure";
const UNAVAILABLE_FAILURE: &str = "Unavailable";
const PRESENT: u8 = 1;
const ABSENT: u8 = 0;

pub struct BinaryStatementBuilder<'t, 'a> {
    ts: &'t Ts<'a>,
    codec: &'t dyn BinaryLayoutCodec,
    layout: &'t BinaryLayout<'t>,
    types: TsTypeMapper<'t, 'a>,
    standalone: bool,
    requirements: TsRequirementBuilder<'t, 'a>,
    import_minors: ImportMinorTable<'t>,
    local_count: Cell<usize>,
    specialize_requirements: Cell<bool>,
}

impl<'t, 'a> BinaryStatementBuilder<'t, 'a> {
    /// # Panics
    ///
    /// When `layout` has another flag width than `codec`.
    pub fn new(
        ts: &'t Ts<'a>,
        codec: &'t dyn BinaryLayoutCodec,
        layout: &'t BinaryLayout<'t>,
    ) -> Self {
        assert_eq!(
            layout.flag_width(),
            codec.flag_width(),
            "the layout has the codec's flag width"
        );

        Self {
            ts,
            codec,
            layout,
            types: TsTypeMapper::new(ts),
            standalone: false,
            requirements: TsRequirementBuilder::new(ts, layout.requirements()),
            import_minors: ImportMinorTable::new(layout.schema(), layout.additions()),
            local_count: Cell::new(0),
            specialize_requirements: Cell::new(true),
        }
    }

    pub fn write_unspecialized_value(&self, ty: &TypeShape<'_>, value: &str) -> Vec<Statement<'a>> {
        let prev = self.specialize_requirements.replace(false);
        let stmts = self.write_value(ty, value);

        self.specialize_requirements.set(prev);

        stmts
    }

    pub fn read_unspecialized_value(&self, ty: &TypeShape<'_>, target: &str) -> Vec<Statement<'a>> {
        let prev = self.specialize_requirements.replace(false);
        let stmts = self.read_value(ty, target);

        self.specialize_requirements.set(prev);

        stmts
    }

    pub(super) fn resolve_int(
        &self,
        kind: NumberKind,
        bounds: &typedef_schema::Range,
    ) -> IntEncoding {
        if self.specialize_requirements.get() {
            IntEncoding::resolve(kind, bounds)
        } else {
            IntEncoding::resolve(kind, &typedef_schema::Range::default())
        }
    }

    pub(super) fn resolve_length(&self, length: Length) -> LengthEncoding {
        if self.specialize_requirements.get() {
            LengthEncoding::resolve(length)
        } else {
            LengthEncoding::Varuint
        }
    }

    pub(super) fn resolve_utf16_le_length(&self, length: Length) -> LengthEncoding {
        if self.specialize_requirements.get() {
            LengthEncoding::resolve_utf16_le(length)
        } else {
            LengthEncoding::Varuint
        }
    }

    pub(super) fn with_definitions(mut self, namespace: &'t str) -> Self {
        self.types = self.types.with_namespace(namespace);
        self.standalone = true;

        self
    }

    pub(super) fn codec_name(&self, name: &str) -> String {
        if self.standalone {
            format!("{name}Codec")
        } else {
            self.types.map_declared_name(name)
        }
    }

    pub fn codec(&self) -> &'t dyn BinaryLayoutCodec {
        self.codec
    }

    pub fn layout(&self) -> &'t BinaryLayout<'t> {
        self.layout
    }

    pub fn create_writer_parameter(&self) -> Parameter<'a> {
        Parameter::new(
            WRITER,
            self.ts.create_type(
                self.ts.import_runtime(self.codec.create_writer_symbol()),
                Vec::new(),
            ),
        )
    }

    pub fn create_reader_parameter(&self) -> Parameter<'a> {
        Parameter::new(
            READER,
            self.ts.create_type(
                self.ts.import_runtime(self.codec.create_reader_symbol()),
                Vec::new(),
            ),
        )
    }

    pub fn ts(&self) -> &'t Ts<'a> {
        self.ts
    }

    pub fn types(&self) -> &TsTypeMapper<'t, 'a> {
        &self.types
    }

    pub fn requirements(&self) -> &TsRequirementBuilder<'t, 'a> {
        &self.requirements
    }

    pub fn reset_locals(&self) {
        self.local_count.set(0);
    }

    fn create_local(&self, base: &str) -> String {
        let index = self.local_count.get();

        self.local_count.set(index + 1);

        format!("{base}{index}")
    }

    fn create_writer_call(&self, method: &str, arguments: Vec<Expression<'a>>) -> Expression<'a> {
        self.ts
            .create_method_call(self.ts.create_id(WRITER), method, arguments)
    }

    fn create_reader_call(&self, method: &str, arguments: Vec<Expression<'a>>) -> Expression<'a> {
        self.ts
            .create_method_call(self.ts.create_id(READER), method, arguments)
    }

    fn create_int_literal(&self, kind: NumberKind, value: i128) -> Expression<'a> {
        if kind.is_64_bit_integer() {
            self.ts.create_bigint_literal(value)
        } else if let Ok(v) = u32::try_from(value) {
            self.ts.create_number_literal(f64::from(v))
        } else {
            let v = i32::try_from(value).expect("non-64-bit integer fits in i32");

            self.ts.create_number_literal(f64::from(v))
        }
    }

    pub fn create_tag_write(&self, tag: &TagPlan, ordinal: Expression<'a>) -> Vec<Statement<'a>> {
        if let Some(width) = tag.constant_width() {
            return self.write_tag_width(width, ordinal);
        }

        let local = self.create_local("tag");
        let mut stmts = vec![self.ts.create_const(&local, None, ordinal)];

        stmts.push(self.build_tag_write_chain(&tag.widths, &local));

        stmts
    }

    fn build_tag_write_chain(
        &self,
        transitions: &[TagWidthTransition],
        local: &str,
    ) -> Statement<'a> {
        let (first, rest) = transitions
            .split_first()
            .expect("TagPlan has at least one transition");
        let lower = self.write_tag_width(first.width, self.ts.create_id(local));

        if rest.is_empty() {
            return self.ts.create_block(lower);
        }

        let next_since = rest[0].since;
        let upper = if rest.len() == 1 {
            self.write_tag_width(rest[0].width, self.ts.create_id(local))
        } else {
            vec![self.build_tag_write_chain(rest, local)]
        };

        self.ts.create_if(
            self.ts.create_binary(
                self.ts.create_member(self.ts.create_id(WRITER), MINOR),
                BinaryOperator::LessThan,
                self.ts.create_number_literal(next_since),
            ),
            lower,
            Some(upper),
        )
    }

    fn write_tag_width(&self, width: TagWidth, ordinal: Expression<'a>) -> Vec<Statement<'a>> {
        match width {
            TagWidth::Zero => Vec::new(),
            TagWidth::U8 => vec![
                self.ts
                    .create_expression_statement(self.create_writer_call("writeU8", vec![ordinal])),
            ],
            TagWidth::U16 => vec![self.ts.create_expression_statement(
                self.create_writer_call("writeFixed16", vec![ordinal]),
            )],
            TagWidth::U32 => vec![self.ts.create_expression_statement(
                self.create_writer_call("writeFixed32", vec![ordinal]),
            )],
        }
    }

    pub fn create_tag_read(&self, tag: &TagPlan) -> Expression<'a> {
        if let Some(width) = tag.constant_width() {
            return self.read_tag_width(width);
        }

        self.build_tag_read_chain(&tag.widths)
    }

    fn build_tag_read_chain(&self, transitions: &[TagWidthTransition]) -> Expression<'a> {
        let (first, rest) = transitions
            .split_first()
            .expect("TagPlan has at least one transition");
        let lower = self.read_tag_width(first.width);

        if rest.is_empty() {
            return lower;
        }

        let next_since = rest[0].since;
        let upper = self.build_tag_read_chain(rest);

        self.ts.create_conditional(
            self.ts.create_binary(
                self.ts.create_member(self.ts.create_id(READER), MINOR),
                BinaryOperator::LessThan,
                self.ts.create_number_literal(next_since),
            ),
            lower,
            upper,
        )
    }

    fn read_tag_width(&self, width: TagWidth) -> Expression<'a> {
        match width {
            TagWidth::Zero => self.ts.create_number_literal(0),
            TagWidth::U8 => self.create_reader_call("readU8", Vec::new()),
            TagWidth::U16 => self.create_reader_call("readFixed16", Vec::new()),
            TagWidth::U32 => self.create_reader_call("readFixed32", Vec::new()),
        }
    }

    pub(super) fn create_length_write_statements(
        &self,
        encoding: LengthEncoding,
        length_expr: Expression<'a>,
        requirement: Length,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let mut stmts = Vec::new();
        let len_val = if !requirement.is_any() || !matches!(encoding, LengthEncoding::Varuint) {
            let local = self.create_local("len");

            stmts.push(ts.create_const(&local, None, length_expr));
            if !requirement.is_any() {
                let mut args = vec![ts.create_id(&local)];

                args.extend(self.requirements.create_length_arguments(requirement));
                stmts.push(
                    ts.create_expression_statement(self.create_writer_call("validateLength", args)),
                );
            }

            ts.create_id(&local)
        } else {
            length_expr
        };

        match encoding {
            LengthEncoding::Exact(expected) => {
                stmts.push(ts.create_if(
                    ts.create_binary(
                        len_val,
                        BinaryOperator::StrictInequality,
                        ts.create_number_literal(expected),
                    ),
                    vec![ts.create_throw(ts.create_new(
                        ts.create_global("RangeError"),
                        vec![ts.create_string_literal("length does not match exact requirement")],
                    ))],
                    None,
                ));
            }
            LengthEncoding::FixedU8 { min } => {
                let arg = if min == 0 {
                    len_val
                } else {
                    ts.create_binary(
                        len_val,
                        BinaryOperator::Subtraction,
                        ts.create_number_literal(min),
                    )
                };

                stmts.push(
                    ts.create_expression_statement(self.create_writer_call("writeU8", vec![arg])),
                );
            }
            LengthEncoding::FixedU16 { min } => {
                let arg = if min == 0 {
                    len_val
                } else {
                    ts.create_binary(
                        len_val,
                        BinaryOperator::Subtraction,
                        ts.create_number_literal(min),
                    )
                };

                stmts.push(ts.create_expression_statement(
                    self.create_writer_call("writeFixed16", vec![arg]),
                ));
            }
            LengthEncoding::OffsetVaruint { min } => {
                let arg = ts.create_binary(
                    len_val,
                    BinaryOperator::Subtraction,
                    ts.create_number_literal(min),
                );

                stmts.push(ts.create_expression_statement(
                    self.create_writer_call("writeLength", vec![arg]),
                ));
            }
            LengthEncoding::Varuint => {
                stmts.push(ts.create_expression_statement(
                    self.create_writer_call("writeLength", vec![len_val]),
                ));
            }
        }

        stmts
    }

    pub(super) fn create_length_read_expr(
        &self,
        encoding: LengthEncoding,
        requirement: Length,
    ) -> Expression<'a> {
        let ts = self.ts;
        let raw = match encoding {
            LengthEncoding::Exact(expected) => ts.create_number_literal(expected),
            LengthEncoding::FixedU8 { min } => {
                let read = self.create_reader_call("readU8", Vec::new());

                if min == 0 {
                    read
                } else {
                    ts.create_binary(
                        read,
                        BinaryOperator::Addition,
                        ts.create_number_literal(min),
                    )
                }
            }
            LengthEncoding::FixedU16 { min } => {
                let read = self.create_reader_call("readFixed16", Vec::new());

                if min == 0 {
                    read
                } else {
                    ts.create_binary(
                        read,
                        BinaryOperator::Addition,
                        ts.create_number_literal(min),
                    )
                }
            }
            LengthEncoding::OffsetVaruint { min } => ts.create_binary(
                self.create_reader_call("readLength", Vec::new()),
                BinaryOperator::Addition,
                ts.create_number_literal(min),
            ),
            LengthEncoding::Varuint => {
                if !requirement.is_any() {
                    return self.create_reader_call(
                        "readValidatedLength",
                        self.requirements.create_length_arguments(requirement),
                    );
                }

                return self.create_reader_call("readLength", Vec::new());
            }
        };

        if !requirement.is_any() && !matches!(encoding, LengthEncoding::Exact(_)) {
            let mut args = vec![raw];

            args.extend(self.requirements.create_length_arguments(requirement));

            self.create_reader_call("validateLength", args)
        } else {
            raw
        }
    }

    fn create_flag_check(&self, flags: &[String], bit: Bit) -> Expression<'a> {
        let ts = self.ts;
        let bit_value = ts.create_binary(
            ts.create_id(&flags[bit.unit]),
            BinaryOperator::BitwiseAnd,
            ts.create_number_literal(bit.mask),
        );

        ts.create_binary(
            ts.wrap_in_parentheses(bit_value),
            BinaryOperator::StrictInequality,
            ts.create_number_literal(0),
        )
    }

    fn create_writer_minor_check(&self, minor: u16) -> Expression<'a> {
        let ts = self.ts;

        ts.create_binary(
            ts.create_member(ts.create_id(WRITER), MINOR),
            BinaryOperator::GreaterEqualThan,
            ts.create_number_literal(minor),
        )
    }

    fn create_reader_minor_check(&self, minor: u16) -> Expression<'a> {
        let ts = self.ts;

        ts.create_binary(
            ts.create_member(ts.create_id(READER), MINOR),
            BinaryOperator::GreaterEqualThan,
            ts.create_number_literal(minor),
        )
    }

    pub fn create_version_guard(&self, minor: u16) -> Option<Statement<'a>> {
        let ts = self.ts;
        let runtime_package = self.codec.runtime_package();

        (minor > 0).then(|| {
            let error = ts.import_runtime(RuntimeSymbol::new_value(runtime_package, ENCODE_ERROR));

            let failure =
                ts.import_runtime(RuntimeSymbol::new_value(runtime_package, ENCODE_FAILURE));

            ts.create_if(
                ts.create_binary(
                    ts.create_member(ts.create_id(WRITER), MINOR),
                    BinaryOperator::LessThan,
                    ts.create_number_literal(minor),
                ),
                vec![ts.create_throw(ts.create_new(
                    ts.create_id(error),
                    vec![ts.create_member(ts.create_id(failure), UNAVAILABLE_FAILURE)],
                ))],
                None,
            )
        })
    }

    pub fn wrap_at_import_minor(
        &self,
        side: Side,
        ty: &TypeRef,
        statements: Vec<Statement<'a>>,
    ) -> Vec<Statement<'a>> {
        let Some(minors) = self.import_minors.find(ty) else {
            return statements;
        };
        let ts = self.ts;
        let target = side.object();
        let importer_minor = self.create_local(IMPORTER_MINOR);
        let minor_list = ts.create_array_literal(
            minors
                .iter()
                .map(|minor| ts.create_number_literal(*minor))
                .collect(),
        );
        let mut import_statements = vec![ts.create_const(
            &importer_minor,
            None,
            ts.create_method_call(ts.create_id(target), ENTER_IMPORT_MINOR, vec![minor_list]),
        )];

        import_statements.extend(statements);
        import_statements.push(ts.create_expression_statement(ts.create_assignment(
            ts.create_member(ts.create_id(target), MINOR),
            ts.create_id(&importer_minor),
        )));

        import_statements
    }

    fn find_flag(field: &FieldPlan<'_>) -> Option<Bit> {
        match field.value {
            FieldValue::Flag(bit) => Some(bit),
            _ => None,
        }
    }
}
