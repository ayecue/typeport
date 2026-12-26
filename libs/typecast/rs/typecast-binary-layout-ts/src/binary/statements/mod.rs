mod read;
mod validations;
mod write;

use std::cell::Cell;

use oxc_ast::ast::{BinaryOperator, Expression, Statement};
pub use read::FieldBinding;
use typecast_binary_layout::{BinaryLayout, Bit, FieldPlan, FieldValue};
use typecast_ts::TsRequirementBuilder;
use typedef_schema::{ImportMinorTable, TypeRef};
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
