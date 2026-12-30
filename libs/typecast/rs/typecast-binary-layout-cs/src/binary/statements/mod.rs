mod length;
mod property;
mod range;

use std::cell::Cell;

pub use property::Property;
use typecast_binary_layout::{
    BinaryLayout, Bit, BlockPlan, FieldPlan, FieldValue, FieldsPlan, FlagWidth, IntEncoding,
    LengthEncoding, ListEncoding, Presence,
};
use typecast_cs::CsRequirementBuilder;
use typedef_cs::{CsCode, CsLiteral, CsNumber, CsOwner, CsText, CsType, PropertyForm};
use typedef_schema::{
    FillSource, ImportMinorTable, NumberKind, StringEncoding, TypeRef, TypeShape,
};

use crate::BinaryLayoutCodec;

const WRITER: &str = "writer";
const READER: &str = "reader";

pub struct BinaryStatementBuilder<'p, 'd> {
    codec: &'p dyn BinaryLayoutCodec,
    layout: &'p BinaryLayout<'d>,
    requirements: CsRequirementBuilder<'p>,
    import_minors: ImportMinorTable<'d>,
    locals: Cell<usize>,
    specialize_requirements: Cell<bool>,
}

impl<'p, 'd> BinaryStatementBuilder<'p, 'd> {
    /// # Panics
    ///
    /// When `layout` has another flag width than `codec`.
    pub fn new(codec: &'p dyn BinaryLayoutCodec, layout: &'p BinaryLayout<'d>) -> Self {
        assert_eq!(
            layout.flag_width(),
            codec.flag_width(),
            "the layout has the codec's flag width"
        );

        Self {
            codec,
            layout,
            requirements: CsRequirementBuilder::new(layout.requirements()),
            import_minors: ImportMinorTable::new(layout.schema(), layout.additions()),
            locals: Cell::new(0),
            specialize_requirements: Cell::new(true),
        }
    }

    pub fn write_unspecialized_value(&self, code: &mut CsCode, shape: &TypeShape<'d>, value: &str) {
        let prev = self.specialize_requirements.replace(false);

        self.write_value(code, shape, value);
        self.specialize_requirements.set(prev);
    }

    pub fn read_unspecialized_value(&self, code: &mut CsCode, shape: &TypeShape<'d>, target: &str) {
        let prev = self.specialize_requirements.replace(false);

        self.read_value(code, shape, target);
        self.specialize_requirements.set(prev);
    }

    fn resolve_int(&self, kind: NumberKind, bounds: &typedef_schema::Range) -> IntEncoding {
        if self.specialize_requirements.get() {
            IntEncoding::resolve(kind, bounds)
        } else {
            IntEncoding::resolve(kind, &typedef_schema::Range::default())
        }
    }

    fn resolve_length(&self, length: typedef_schema::Length) -> LengthEncoding {
        if self.specialize_requirements.get() {
            LengthEncoding::resolve(length)
        } else {
            LengthEncoding::Varuint
        }
    }

    fn resolve_utf16_le_length(&self, length: typedef_schema::Length) -> LengthEncoding {
        if self.specialize_requirements.get() {
            LengthEncoding::resolve_utf16_le(length)
        } else {
            LengthEncoding::Varuint
        }
    }

    pub fn codec(&self) -> &'p dyn BinaryLayoutCodec {
        self.codec
    }

    pub fn create_owner(&self, name: String, fields: &FieldsPlan<'d>) -> CsOwner {
        CsOwner::new(
            self.layout.schema(),
            name,
            fields
                .properties()
                .into_iter()
                .map(|property| property.field),
        )
    }

    pub fn layout(&self) -> &'p BinaryLayout<'d> {
        self.layout
    }

    pub fn requirements(&self) -> &CsRequirementBuilder<'p> {
        &self.requirements
    }

    pub fn reset_locals(&self) {
        self.locals.set(0);
    }

    fn create_local(&self, base: &str) -> String {
        let index = self.locals.get();

        self.locals.set(index + 1);

        format!("{base}{index}")
    }

    pub fn write_at_import_minor(
        &self,
        code: &mut CsCode,
        object: &str,
        ty: &TypeRef,
        write: impl FnOnce(&mut CsCode),
    ) {
        let Some(minors) = self.import_minors.find(ty) else {
            write(code);

            return;
        };
        let importer_minor = self.create_local("importerMinor");
        let minor_list = minors
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ");

        code.write_line(format!(
            "var {importer_minor} = {object}.EnterImportMinor({minor_list});"
        ));
        write(code);
        code.write_line(format!("{object}.Minor = {importer_minor};"));
    }

    fn write_in_path(
        &self,
        code: &mut CsCode,
        side: &str,
        path: &[usize],
        shape: &TypeShape<'_>,
        body: impl FnOnce(&mut CsCode),
    ) {
        if !self.layout.requirements().requires(shape) {
            body(code);

            return;
        }

        for &position in path {
            code.write_line(format!("{side}.Enter({position});"));
        }

        body(code);
        for _ in path {
            code.write_line(format!("{side}.Exit();"));
        }
    }

    fn requires_entries(&self, key: &TypeShape<'_>, value: &TypeShape<'_>) -> bool {
        self.layout.requirements().requires(key) || self.layout.requirements().requires(value)
    }

    fn write_item_loop(
        code: &mut CsCode,
        side: &str,
        requires: bool,
        head: String,
        body: impl FnOnce(&mut CsCode),
    ) {
        if requires {
            code.write_line(format!("{side}.Enter(-1);"));
        }

        code.write_block(head, |code| {
            if requires {
                code.write_line(format!("{side}.Advance();"));
            }

            body(code);
        });
        if requires {
            code.write_line(format!("{side}.Exit();"));
        }
    }

    pub fn write_fields(
        &self,
        code: &mut CsCode,
        plan: &FieldsPlan<'_>,
        owner: &CsOwner,
        source: &str,
    ) {
        for block in &plan.blocks {
            if block.since == 0 {
                self.write_block(code, block, owner, source);
            } else {
                code.write_block(format!("if ({WRITER}.Minor >= {})", block.since), |code| {
                    self.write_block(code, block, owner, source);
                });
            }
        }
    }

    fn write_block(&self, code: &mut CsCode, block: &BlockPlan<'_>, owner: &CsOwner, source: &str) {
        let errors = self.codec.error_path();
        let mut packed_locals: Vec<(usize, String)> = Vec::new();

        for (idx, field) in block.fields.iter().enumerate() {
            if let FieldValue::PackedInt {
                kind, min, span, ..
            } = field.value
            {
                let property = Property::new(self.layout.schema(), field, owner);
                let access = format!("{source}.{}", property.cs.name);
                let local = self.create_local("packed");

                code.write_line(format!("int {local} = 0;"));
                self.write_in_path(code, WRITER, &field.validation_path(), &field.ty, |code| {
                    let val = match CsRequirementBuilder::resolve_bounds(kind, &field.ty) {
                        Some(bounds) => Self::generate_range_check(WRITER, kind, &access, &bounds),
                        None => access.clone(),
                    };
                    let diff = Self::format_offset_diff(kind, &val, min);

                    code.write_line(format!("var {local}Diff = {diff};"));
                    code.write_block(
                        format!("if ({local}Diff < 0 || {local}Diff > {span})"),
                        |code| {
                            code.write_line(format!(
                                "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                            ));
                        },
                    );
                    code.write_line(format!("{local} = (int){local}Diff;"));
                });
                packed_locals.push((idx, local));
            }
        }

        for unit in 0..block.flags.len() {
            let terms: Vec<String> = block
                .fields
                .iter()
                .enumerate()
                .flat_map(|(idx, field)| {
                    let packed = packed_locals
                        .iter()
                        .find(|(i, _)| *i == idx)
                        .map(|(_, l)| l.as_str());

                    Self::create_flag_terms(
                        &Property::new(self.layout.schema(), field, owner),
                        source,
                        unit,
                        packed,
                    )
                })
                .collect();

            let flags = (!terms.is_empty()).then(|| terms.join(" | "));

            code.write_line(self.codec.format_flags_write(flags.as_deref()));
        }

        if block.fixed_bytes > 0 && self.codec.flag_width() == FlagWidth::BYTE {
            code.write_line(format!("{WRITER}.Reserve({});", block.fixed_bytes));
        }

        for fixed in &block.fixed_fields {
            self.write_field(code, &block.fields[fixed.index], owner, source);
        }

        for &index in &block.tail_fields {
            self.write_field(code, &block.fields[index], owner, source);
        }
    }

    fn format_offset_diff(kind: NumberKind, value_expr: &str, min: i128) -> String {
        if kind == NumberKind::U64 {
            let min_u = u64::try_from(min).expect("u64 min >= 0");

            if min_u == 0 {
                format!("(decimal)({value_expr})")
            } else {
                format!("((decimal)({value_expr}) - {min_u}m)")
            }
        } else if min == 0 {
            format!("(long)({value_expr})")
        } else {
            format!("((long)({value_expr}) - {min}L)")
        }
    }

    fn create_flag_terms(
        property: &Property<'_, '_>,
        source: &str,
        unit: usize,
        packed_local: Option<&str>,
    ) -> Vec<String> {
        let access = format!("{source}.{}", property.cs.name);

        if let Presence::OptionalNullableBool(bits) = property.plan.presence {
            if bits.unit != unit {
                return Vec::new();
            }

            let code_expr = format!(
                "(!{access}.HasValue ? 0 : {access}.Value == null ? 1 : ({access}.Value.Value ? 3 : 2))"
            );
            let shifted = if bits.shift == 0 {
                code_expr
            } else {
                format!("({code_expr} << {})", bits.shift)
            };

            return vec![shifted];
        }

        if let FieldValue::PackedInt { bits, .. } = property.plan.value {
            if bits.unit != unit {
                return Vec::new();
            }

            let local = packed_local.expect("packed local created above");
            let shifted = if bits.shift == 0 {
                local.to_owned()
            } else {
                format!("({local} << {})", bits.shift)
            };

            return vec![shifted];
        }

        let present = || match property.cs.form() {
            PropertyForm::OptionalNullable => format!("{access}.HasValue"),
            _ => format!("{access} != null"),
        };
        let non_null = || match property.cs.form() {
            PropertyForm::OptionalNullable => {
                format!("({access}.HasValue && {access}.Value != null)")
            }
            _ => format!("{access} != null"),
        };
        let flag = || match property.cs.form() {
            PropertyForm::Mandatory => access.clone(),
            PropertyForm::OptionalNullable => {
                format!("({access}.HasValue && {access}.Value == true)")
            }
            PropertyForm::Optional | PropertyForm::Nullable => format!("{access} == true"),
        };
        let presence = property.plan.presence;
        let value_flag = match property.plan.value {
            FieldValue::Flag(bit) => Some(bit),
            _ => None,
        };

        [
            presence.present_bit().map(|bit| (bit, present())),
            presence.non_null_bit().map(|bit| (bit, non_null())),
            value_flag.map(|bit| (bit, flag())),
        ]
        .into_iter()
        .flatten()
        .filter(|(bit, _)| bit.unit == unit)
        .map(|(bit, condition)| format!("({condition} ? {} : 0)", bit.mask))
        .collect()
    }

    fn write_field(&self, code: &mut CsCode, field: &FieldPlan<'_>, owner: &CsOwner, source: &str) {
        let ty = match &field.value {
            FieldValue::Flag(_)
            | FieldValue::PackedOptionalNullableBool
            | FieldValue::PackedInt { .. } => return,
            FieldValue::Flatten { fields, .. } => {
                self.write_in_path(code, WRITER, &field.validation_path(), &field.ty, |code| {
                    self.write_fields(code, fields, owner, source);
                });

                return;
            }
            FieldValue::Value(ty) => ty,
        };
        let property = Property::new(self.layout.schema(), field, owner);
        let access = format!("{source}.{}", property.cs.name);
        let value_type = ty.is_value_type();
        let (condition, value) = match property.cs.form() {
            PropertyForm::Mandatory => (None, access.clone()),
            PropertyForm::Optional | PropertyForm::Nullable => (
                Some(format!("{access} != null")),
                if value_type {
                    format!("{access}.Value")
                } else {
                    format!("{access}!")
                },
            ),
            PropertyForm::OptionalNullable => (
                Some(format!("{access}.HasValue && {access}.Value != null")),
                if value_type {
                    format!("{access}.Value.Value")
                } else {
                    format!("{access}.Value!")
                },
            ),
        };

        self.write_in_path(code, WRITER, &field.validation_path(), &field.ty, |code| {
            self.write_at_import_minor(code, WRITER, &field.field.ty, |code| match condition {
                None => self.write_value(code, ty, &value),
                Some(condition) => code.write_block(format!("if ({condition})"), |code| {
                    self.write_value(code, ty, &value);
                }),
            });
        });
    }

    fn write_number_value(
        &self,
        code: &mut CsCode,
        kind: NumberKind,
        bounds: &typedef_schema::Range,
        shape: &TypeShape<'_>,
        value: &str,
    ) {
        let errors = self.codec.error_path();
        let checked = match CsRequirementBuilder::resolve_bounds(kind, shape) {
            Some(bounds) => Self::generate_range_check(WRITER, kind, value, &bounds),
            None => value.to_owned(),
        };
        let encoding = self.resolve_int(kind, bounds);

        match encoding {
            IntEncoding::Constant(expected) => {
                let cmp = if kind == NumberKind::U64 {
                    format!("({checked}) != {}ul", u64::try_from(expected).expect("u64"))
                } else {
                    format!("(long)({checked}) != {expected}L")
                };

                code.write_block(format!("if ({cmp})"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
            }
            IntEncoding::FixedU8 { min } if !(kind == NumberKind::U8 && min == 0) => {
                let diff = self.create_local("diff");

                code.write_line(format!(
                    "var {diff} = {};",
                    Self::format_offset_diff(kind, &checked, min)
                ));
                code.write_block(format!("if ({diff} < 0 || {diff} > 255)"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
                code.write_line(format!("{WRITER}.WriteU8((byte){diff});"));
            }
            IntEncoding::FixedU16 { min } => {
                let diff = self.create_local("diff");

                code.write_line(format!(
                    "var {diff} = {};",
                    Self::format_offset_diff(kind, &checked, min)
                ));
                code.write_block(format!("if ({diff} < 0 || {diff} > 65535)"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
                code.write_line(format!("{WRITER}.WriteFixed16((ushort){diff});"));
            }
            IntEncoding::UnsignedVarint { min }
                if !(matches!(kind, NumberKind::U16 | NumberKind::U32 | NumberKind::U64)
                    && min == 0) =>
            {
                let diff = self.create_local("diff");

                if kind == NumberKind::U64 {
                    let min_u = u64::try_from(min).expect("u64 min >= 0");
                    let val_local = self.create_local("val");

                    code.write_line(format!("var {val_local} = {checked};"));
                    code.write_block(format!("if ({val_local} < {min_u}ul)"), |code| {
                        code.write_line(format!(
                            "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                        ));
                    });
                    code.write_line(format!("{WRITER}.WriteVaruint({val_local} - {min_u}ul);"));
                } else {
                    let val_local = self.create_local("val");

                    code.write_line(format!("var {val_local} = (long)({checked});"));
                    code.write_block(format!("if ({val_local} < {min}L)"), |code| {
                        code.write_line(format!(
                            "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                        ));
                    });
                    code.write_line(format!(
                        "var {diff} = unchecked((ulong)({val_local} - {min}L));"
                    ));
                    code.write_line(format!("{WRITER}.WriteVaruint({diff});"));
                }
            }
            IntEncoding::NegatedVarint { max } => {
                let val_local = self.create_local("val");

                code.write_line(format!("var {val_local} = (long)({checked});"));
                code.write_block(format!("if ({val_local} > {max}L)"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
                code.write_line(format!(
                    "{WRITER}.WriteVaruint(unchecked((ulong)({max}L - {val_local})));"
                ));
            }
            _ => {
                code.write_line(format!(
                    "{WRITER}.Write{}({checked});",
                    kind.to_method_suffix()
                ));
            }
        }
    }

    pub fn write_value(&self, code: &mut CsCode, shape: &TypeShape<'_>, value: &str) {
        match shape {
            TypeShape::Bool => code.write_line(format!("{WRITER}.WriteBool({value});")),
            TypeShape::Char => code.write_line(format!("{WRITER}.WriteChar({value});")),
            TypeShape::String(StringEncoding::Utf8, requirements) => {
                let len_enc = self.resolve_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if requirements.is_any() {
                        code.write_line(format!("{WRITER}.WriteString({value});"));
                    } else {
                        let arguments = self.requirements.create_string_arguments(requirements);

                        code.write_line(format!(
                            "{WRITER}.WriteValidatedString({value}, {arguments});"
                        ));
                    }

                    return;
                }

                let text = self.create_local("text");
                let size = self.create_local("size");

                code.write_line(format!("var {text} = {value};"));
                code.write_line(format!(
                    "var {size} = global::Typeport.Typecast.Binary.Write.BinaryWriter.Utf8.GetByteCount({text});"
                ));
                self.write_length_encoded(code, len_enc, &size, requirements.length);

                if requirements.is_any() {
                    code.write_line(format!("{WRITER}.WriteStringBody({text}, {size});"));
                } else {
                    let arguments = self.requirements.create_string_arguments(requirements);

                    code.write_line(format!(
                        "{WRITER}.WriteValidatedStringBody({text}, {size}, {arguments});"
                    ));
                }
            }
            TypeShape::String(StringEncoding::Utf16Le, requirements) => {
                let len_enc = self.resolve_utf16_le_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if requirements.is_any() {
                        code.write_line(format!("{WRITER}.WriteUtf16Le({value});"));
                    } else {
                        let arguments = self.requirements.create_string_arguments(requirements);

                        code.write_line(format!(
                            "{WRITER}.WriteValidatedUtf16Le({value}, {arguments});"
                        ));
                    }

                    return;
                }

                let text = self.create_local("text");

                code.write_line(format!("var {text} = {value};"));
                self.write_length_encoded(
                    code,
                    len_enc,
                    &format!("{text}.Length"),
                    typedef_schema::Length::ANY,
                );

                if requirements.is_any() {
                    code.write_line(format!("{WRITER}.WriteUtf16LeBody({text});"));
                } else {
                    let arguments = self.requirements.create_string_arguments(requirements);

                    code.write_line(format!(
                        "{WRITER}.WriteValidatedUtf16LeBody({text}, {arguments});"
                    ));
                }
            }
            TypeShape::Bytes(length) => {
                let len_enc = self.resolve_length(*length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if length.is_any() {
                        code.write_line(format!("{WRITER}.WriteBytes({value});"));
                    } else {
                        code.write_line(format!(
                            "{WRITER}.WriteValidatedBytes({value}, {});",
                            CsRequirementBuilder::create_length_arguments(*length)
                        ));
                    }

                    return;
                }

                let bytes = self.create_local("bytes");

                code.write_line(format!("var {bytes} = {value};"));
                self.write_length_encoded(code, len_enc, &format!("{bytes}.Length"), *length);
                code.write_line(format!("{WRITER}.WriteRaw({bytes});"));
            }
            TypeShape::Number(kind, bounds) => {
                self.write_number_value(code, *kind, bounds, shape, value);
            }
            TypeShape::Enumeration(name) | TypeShape::Struct(name) | TypeShape::Union(name) => {
                code.write_line(format!(
                    "{}.Write({WRITER}, {value});",
                    name.to_codec_class_name()
                ));
            }
            TypeShape::Nullable(inner) => {
                let local = self.create_local("value");

                code.write_line(format!("var {local} = {value};"));
                code.write_block(format!("if ({local} == null)"), |code| {
                    code.write_line(self.codec.format_presence_write(false));
                });
                code.write_block("else", |code| {
                    code.write_line(self.codec.format_presence_write(true));

                    let present = if inner.is_value_type() {
                        format!("{local}.Value")
                    } else {
                        local.clone()
                    };

                    self.write_value(code, inner, &present);
                });
            }
            TypeShape::List(item, length) => {
                let items = self.create_local("items");

                code.write_line(format!("var {items} = {value};"));
                self.write_length_encoded(
                    code,
                    self.resolve_length(*length),
                    &format!("{items}.Count"),
                    *length,
                );

                match ListEncoding::resolve(item) {
                    ListEncoding::PackedBool => {
                        code.write_line(format!("{WRITER}.WriteBoolList({items});"));
                    }
                    ListEncoding::PackedNullableBool => {
                        code.write_line(format!("{WRITER}.WriteNullableBoolList({items});"));
                    }
                    ListEncoding::PresenceBitset => {
                        let TypeShape::Nullable(inner) = item.as_ref() else {
                            unreachable!("PresenceBitset is always Nullable");
                        };
                        let local = self.create_local("item");

                        code.write_line(format!("{WRITER}.WritePresenceBits({items});"));
                        Self::write_item_loop(
                            code,
                            WRITER,
                            self.layout.requirements().requires(item),
                            format!("foreach (var {local} in {items})"),
                            |code| {
                                code.write_block(format!("if ({local} != null)"), |code| {
                                    let present = if inner.is_value_type() {
                                        format!("{local}.Value")
                                    } else {
                                        local.clone()
                                    };

                                    self.write_value(code, inner, &present);
                                });
                            },
                        );
                    }
                    ListEncoding::Items => {
                        if !self.layout.requirements().requires(item)
                            && let Some(bulk) = Self::bulk_list_write_method(item)
                        {
                            code.write_line(format!("{WRITER}.{bulk}({items});"));
                        } else {
                            let local = self.create_local("item");

                            Self::write_item_loop(
                                code,
                                WRITER,
                                self.layout.requirements().requires(item),
                                format!("foreach (var {local} in {items})"),
                                |code| {
                                    self.write_value(code, item, &local);
                                },
                            );
                        }
                    }
                }
            }
            TypeShape::Record {
                key,
                value: item,
                length,
            } => {
                let record = self.create_local("record");
                let entry = self.create_local("entry");

                code.write_line(format!("var {record} = {value};"));
                self.write_length_encoded(
                    code,
                    self.resolve_length(*length),
                    &format!("{record}.Count"),
                    *length,
                );
                Self::write_item_loop(
                    code,
                    WRITER,
                    self.requires_entries(key, item),
                    format!("foreach (var {entry} in {record})"),
                    |code| {
                        self.write_value(code, key, &format!("{entry}.Key"));
                        self.write_value(code, item, &format!("{entry}.Value"));
                    },
                );
            }
        }
    }

    fn bulk_list_write_method(item: &TypeShape<'_>) -> Option<&'static str> {
        match item {
            TypeShape::Number(NumberKind::U8, bounds) if bounds.is_any() => Some("WriteU8List"),
            TypeShape::Number(NumberKind::I8, bounds) if bounds.is_any() => Some("WriteI8List"),
            TypeShape::Number(NumberKind::F32, bounds) if bounds.is_any() => Some("WriteF32List"),
            TypeShape::Number(NumberKind::F64, bounds) if bounds.is_any() => Some("WriteF64List"),
            TypeShape::Number(NumberKind::Fixed32, bounds) if bounds.is_any() => {
                Some("WriteFixed32List")
            }
            TypeShape::Number(NumberKind::Fixed64, bounds) if bounds.is_any() => {
                Some("WriteFixed64List")
            }
            _ => None,
        }
    }

    fn bulk_list_read_method(item: &TypeShape<'_>) -> Option<&'static str> {
        match item {
            TypeShape::Number(NumberKind::U8, bounds) if bounds.is_any() => Some("ReadU8List"),
            TypeShape::Number(NumberKind::I8, bounds) if bounds.is_any() => Some("ReadI8List"),
            TypeShape::Number(NumberKind::F32, bounds) if bounds.is_any() => Some("ReadF32List"),
            TypeShape::Number(NumberKind::F64, bounds) if bounds.is_any() => Some("ReadF64List"),
            TypeShape::Number(NumberKind::Fixed32, bounds) if bounds.is_any() => {
                Some("ReadFixed32List")
            }
            TypeShape::Number(NumberKind::Fixed64, bounds) if bounds.is_any() => {
                Some("ReadFixed64List")
            }
            _ => None,
        }
    }

    /// Class property order.
    pub fn read_fields(
        &self,
        code: &mut CsCode,
        plan: &FieldsPlan<'_>,
        owner: &CsOwner,
    ) -> Vec<String> {
        let mut locals = Vec::new();

        for block in &plan.blocks {
            if block.since == 0 {
                locals.extend(self.read_block(code, block, owner, true));
                continue;
            }

            for field in Self::collect_block_properties(block) {
                let property = Property::new(self.layout.schema(), field, owner);

                let absent = if field.field.fill.is_some() {
                    self.create_fill_expression(plan, field, owner)
                } else {
                    property.cs.format_absent()
                };

                code.write_line(format!(
                    "{} {} = {absent};",
                    property.cs.format_type(),
                    Self::create_field_local(&property),
                ));
            }

            let mut block_locals = Vec::new();

            code.write_block(format!("if ({READER}.Minor >= {})", block.since), |code| {
                block_locals = self.read_block(code, block, owner, false);
            });
            locals.extend(block_locals);
        }

        // Blocks are grouped by minor version; constructor arguments are in declaration order.
        locals.sort_by(|(left, _), (right, _)| left.cmp(right));

        locals
            .into_iter()
            .flat_map(|(_, field_locals)| field_locals)
            .collect()
    }

    fn create_fill_expression(
        &self,
        fields: &FieldsPlan<'_>,
        field: &FieldPlan<'_>,
        owner: &CsOwner,
    ) -> String {
        let schema = self.layout.schema();
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.field.ty)
                .expect("a fill literal has the field's type");

            value.to_cs_literal_in(&field.ty, owner)
        };

        match field.field.fill.as_ref().expect("a fill field") {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(source) => {
                let source = fields
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let property = Property::new(schema, source, owner);

                Self::create_field_local(&property)
            }
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_field = fields
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source_property = Property::new(schema, source_field, owner);
                let source_local = Self::create_field_local(&source_property);
                let mut cases: Vec<String> = values
                    .iter()
                    .map(|(from, to)| {
                        let from = schema
                            .resolve_value(from, &source_field.field.ty)
                            .expect("a map key has the source field's type");

                        format!(
                            "{} => {}",
                            from.to_cs_literal_in(&source_field.ty, owner),
                            map_literal(to)
                        )
                    })
                    .collect();

                // A `bool` map has both values, so C# would report a default branch as unreachable (CS8510).
                if schema.resolve_shape(&source_field.field.ty) != TypeShape::Bool {
                    cases.push(
                        "_ => throw new global::System.InvalidOperationException(\"the fill map is not exhaustive\")"
                            .to_owned(),
                    );
                }

                format!("{source_local} switch {{ {} }}", cases.join(", "))
            }
        }
    }

    fn collect_block_properties<'b, 'e>(block: &'b BlockPlan<'e>) -> Vec<&'b FieldPlan<'e>> {
        let mut properties = Vec::new();

        for field in &block.fields {
            match &field.value {
                FieldValue::Flatten { fields, .. } => properties.extend(fields.properties()),
                _ => properties.push(field),
            }
        }

        properties
    }

    fn create_field_local(property: &Property<'_, '_>) -> String {
        format!("field{}", property.cs.name)
    }

    fn read_block(
        &self,
        code: &mut CsCode,
        block: &BlockPlan<'_>,
        owner: &CsOwner,
        declares: bool,
    ) -> Vec<(Vec<usize>, Vec<String>)> {
        let is_byte = self.codec.flag_width() == FlagWidth::BYTE;
        let flags: Vec<String> = block
            .flags
            .iter()
            .enumerate()
            .map(|(unit, mask)| {
                let local = self.create_local("flags");
                let pair = block.canonical_pairs[unit];

                if is_byte && pair != 0 {
                    code.write_line(format!(
                        "var {local} = {READER}.ReadFlagsChecked({mask}, {pair});"
                    ));
                } else {
                    code.write_line(format!("var {local} = {READER}.ReadFlags({mask});"));
                }

                local
            })
            .collect();

        // Read in wire order: header-only fields, then fixed prefix (with single EnsureUnread),
        // then tail fields. Return each field's locals with its declared position.
        for field in &block.fields {
            if matches!(
                field.value,
                FieldValue::Flag(_)
                    | FieldValue::PackedOptionalNullableBool
                    | FieldValue::PackedInt { .. }
            ) {
                let property = Property::new(self.layout.schema(), field, owner);
                let local = Self::create_field_local(&property);

                self.write_in_path(code, READER, &field.validation_path(), &field.ty, |code| {
                    self.read_field(code, &property, &flags, &local, declares);
                });
            }
        }

        if block.fixed_bytes > 0 && is_byte {
            code.write_line(format!("{READER}.EnsureUnread({});", block.fixed_bytes));
        }

        for fixed in &block.fixed_fields {
            let field = &block.fields[fixed.index];
            let property = Property::new(self.layout.schema(), field, owner);
            let local = Self::create_field_local(&property);

            self.write_in_path(code, READER, &field.validation_path(), &field.ty, |code| {
                self.read_field(code, &property, &flags, &local, declares);
            });
        }

        let mut flatten_locals: Vec<(usize, Vec<String>)> = Vec::new();

        for &index in &block.tail_fields {
            let field = &block.fields[index];

            if let FieldValue::Flatten { fields, .. } = &field.value {
                let mut inner_locals = Vec::new();

                self.write_in_path(code, READER, &field.validation_path(), &field.ty, |code| {
                    inner_locals = self.read_fields(code, fields, owner);
                });
                flatten_locals.push((index, inner_locals));
                continue;
            }

            let property = Property::new(self.layout.schema(), field, owner);
            let local = Self::create_field_local(&property);

            self.write_in_path(code, READER, &field.validation_path(), &field.ty, |code| {
                self.read_field(code, &property, &flags, &local, declares);
            });
        }

        let mut locals = Vec::new();

        for (index, field) in block.fields.iter().enumerate() {
            if let FieldValue::Flatten { .. } = &field.value {
                if let Some((_, inner)) = flatten_locals.iter().find(|(i, _)| *i == index) {
                    locals.push((field.validation_path(), inner.clone()));
                }
            } else {
                let property = Property::new(self.layout.schema(), field, owner);

                locals.push((
                    field.validation_path(),
                    vec![Self::create_field_local(&property)],
                ));
            }
        }

        locals
    }

    fn read_field(
        &self,
        code: &mut CsCode,
        property: &Property<'_, '_>,
        flags: &[String],
        local: &str,
        declares: bool,
    ) {
        let assign = |value: String| {
            if declares {
                format!("{} {local} = {value};", property.cs.format_type())
            } else {
                format!("{local} = {value};")
            }
        };
        let presence = property.plan.presence;

        if let Presence::OptionalNullableBool(bits) = presence {
            let code_local = self.create_local("code");
            let shifted = if bits.shift == 0 {
                format!("({} & 3)", flags[bits.unit])
            } else {
                format!("(({} >> {}) & 3)", flags[bits.unit], bits.shift)
            };

            code.write_line(format!("var {code_local} = {shifted};"));

            let value = format!(
                "{code_local} == 0 ? default : new global::Typeport.Typedef.Core.Values.Optional<bool?>({code_local} == 1 ? (bool?)null : ({code_local} == 3))"
            );

            code.write_line(assign(value));

            return;
        }

        if let FieldValue::PackedInt {
            kind, bits, min, ..
        } = property.plan.value
        {
            let shifted = if bits.shift == 0 {
                format!("({} & {})", flags[bits.unit], bits.value_mask())
            } else {
                format!(
                    "(({} >> {}) & {})",
                    flags[bits.unit],
                    bits.shift,
                    bits.value_mask()
                )
            };
            let cs_ty = kind.to_cs_type();
            let raw_val = if kind == NumberKind::U64 {
                let min_u = u64::try_from(min).expect("u64 min >= 0");

                if min_u == 0 {
                    format!("(ulong){shifted}")
                } else {
                    format!("checked((ulong){shifted} + {min_u}ul)")
                }
            } else if min == 0 {
                format!("({cs_ty}){shifted}")
            } else {
                format!("checked(({cs_ty})((long){shifted} + {min}L))")
            };
            let validated = match CsRequirementBuilder::resolve_bounds(kind, &property.plan.ty) {
                Some(bounds) => Self::generate_range_check(READER, kind, &raw_val, &bounds),
                None => raw_val,
            };

            code.write_line(assign(validated));

            return;
        }

        if let FieldValue::Flag(bit) = property.plan.value {
            let flag = Self::create_flag_check(flags, bit);
            let value = match property.cs.form() {
                PropertyForm::Mandatory => flag,
                PropertyForm::Optional => format!(
                    "{} ? {flag} : (bool?)null",
                    Self::create_flag_check(flags, presence.present_bit().expect("present"))
                ),
                PropertyForm::Nullable => format!(
                    "{} ? {flag} : (bool?)null",
                    Self::create_flag_check(flags, presence.non_null_bit().expect("non-null"))
                ),
                PropertyForm::OptionalNullable => format!(
                    "{} ? new global::Typeport.Typedef.Core.Values.Optional<bool?>({} ? {flag} : (bool?)null) : default",
                    Self::create_flag_check(flags, presence.present_bit().expect("present")),
                    Self::create_flag_check(flags, presence.non_null_bit().expect("non-null"))
                ),
            };

            code.write_line(assign(value));

            return;
        }

        self.write_at_import_minor(code, READER, &property.plan.field.ty, |code| {
            self.read_field_value(code, property, flags, local, declares);
        });
    }

    fn read_field_value(
        &self,
        code: &mut CsCode,
        property: &Property<'_, '_>,
        flags: &[String],
        local: &str,
        declares: bool,
    ) {
        let assign = |value: String| {
            if declares {
                format!("{} {local} = {value};", property.cs.format_type())
            } else {
                format!("{local} = {value};")
            }
        };
        let presence = property.plan.presence;
        let inner_type = property.cs.inner().to_cs_type();
        let FieldValue::Value(ty) = &property.plan.value else {
            unreachable!("flattened and header fields are read in their place");
        };

        if property.cs.form() == PropertyForm::Mandatory {
            if let Some(value) = self.read_expression(ty) {
                code.write_line(assign(value));
            } else {
                let read = self.create_local("value");

                self.read_value(code, ty, &read);
                code.write_line(assign(read));
            }

            return;
        }

        if declares {
            code.write_line(format!(
                "{} {local} = {};",
                property.cs.format_type(),
                match property.cs.form() {
                    PropertyForm::OptionalNullable => "default",
                    _ => "null",
                }
            ));
        }

        let read_into = |code: &mut CsCode, wrap: &dyn Fn(String) -> String| {
            let read = self.create_local("value");

            self.read_value(code, ty, &read);
            code.write_line(format!("{local} = {};", wrap(read)));
        };

        match property.cs.form() {
            PropertyForm::Optional => code.write_block(
                format!(
                    "if ({})",
                    Self::create_flag_check(flags, presence.present_bit().expect("present"))
                ),
                |code| {
                    read_into(code, &|read| read);
                },
            ),
            PropertyForm::Nullable => code.write_block(
                format!(
                    "if ({})",
                    Self::create_flag_check(flags, presence.non_null_bit().expect("non-null"))
                ),
                |code| {
                    read_into(code, &|read| read);
                },
            ),
            PropertyForm::OptionalNullable => code.write_block(
                format!(
                    "if ({})",
                    Self::create_flag_check(flags, presence.present_bit().expect("present"))
                ),
                |code| {
                    code.write_block(
                        format!(
                            "if ({})",
                            Self::create_flag_check(
                                flags,
                                presence.non_null_bit().expect("non-null")
                            )
                        ),
                        |code| {
                            read_into(code, &|read| {
                                format!("new global::Typeport.Typedef.Core.Values.Optional<{inner_type}?>({read})")
                            });
                        },
                    );
                    code.write_block("else", |code| {
                        code.write_line(format!(
                            "{local} = new global::Typeport.Typedef.Core.Values.Optional<{inner_type}?>(null);"
                        ));
                    });
                },
            ),
            PropertyForm::Mandatory => unreachable!("read above"),
        }
    }

    fn read_number_expression(
        &self,
        kind: NumberKind,
        bounds: &typedef_schema::Range,
        shape: &TypeShape<'_>,
    ) -> String {
        let encoding = self.resolve_int(kind, bounds);
        let cs_ty = kind.to_cs_type();

        let value = match encoding {
            IntEncoding::Constant(val) => {
                return if kind == NumberKind::U64 {
                    format!("{}ul", u64::try_from(val).expect("u64"))
                } else {
                    format!("({cs_ty})({val}L)")
                };
            }
            IntEncoding::FixedU8 { min } if !(kind == NumberKind::U8 && min == 0) => {
                if kind == NumberKind::U64 {
                    let min_u = u64::try_from(min).expect("u64 min >= 0");

                    if min_u == 0 {
                        format!("(ulong){READER}.ReadU8()")
                    } else {
                        format!("checked((ulong){READER}.ReadU8() + {min_u}ul)")
                    }
                } else if min == 0 {
                    format!("({cs_ty}){READER}.ReadU8()")
                } else {
                    format!("checked(({cs_ty})((long){READER}.ReadU8() + {min}L))")
                }
            }
            IntEncoding::FixedU16 { min } => {
                if kind == NumberKind::U64 {
                    let min_u = u64::try_from(min).expect("u64 min >= 0");

                    if min_u == 0 {
                        format!("(ulong){READER}.ReadFixed16()")
                    } else {
                        format!("checked((ulong){READER}.ReadFixed16() + {min_u}ul)")
                    }
                } else if min == 0 {
                    format!("({cs_ty}){READER}.ReadFixed16()")
                } else {
                    format!("checked(({cs_ty})((long){READER}.ReadFixed16() + {min}L))")
                }
            }
            IntEncoding::UnsignedVarint { min }
                if !(matches!(kind, NumberKind::U16 | NumberKind::U32 | NumberKind::U64)
                    && min == 0) =>
            {
                if kind == NumberKind::U64 {
                    let min_u = u64::try_from(min).expect("u64 min >= 0");

                    format!("checked({READER}.ReadVaruint() + {min_u}ul)")
                } else if min == 0 {
                    format!("checked(({cs_ty}){READER}.ReadVaruint())")
                } else {
                    format!("checked(({cs_ty})(checked((long){READER}.ReadVaruint()) + {min}L))")
                }
            }
            IntEncoding::NegatedVarint { max } => {
                format!("checked(({cs_ty})({max}L - checked((long){READER}.ReadVaruint())))")
            }
            _ => format!("{READER}.Read{}()", kind.to_method_suffix()),
        };

        match CsRequirementBuilder::resolve_bounds(kind, shape) {
            Some(bounds) => Self::generate_range_check(READER, kind, &value, &bounds),
            None => value,
        }
    }

    pub fn read_expression(&self, shape: &TypeShape<'_>) -> Option<String> {
        Some(match shape {
            TypeShape::Bool => format!("{READER}.ReadBool()"),
            TypeShape::Char => format!("{READER}.ReadChar()"),
            TypeShape::String(StringEncoding::Utf8, requirements) => {
                let len_enc = self.resolve_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if requirements.is_any() {
                        format!("{READER}.ReadString()")
                    } else {
                        let arguments = self.requirements.create_string_arguments(requirements);

                        format!("{READER}.ReadValidatedString({arguments})")
                    }
                } else {
                    let len = Self::read_length_encoded(len_enc, typedef_schema::Length::ANY);

                    if requirements.is_any() {
                        format!("{READER}.ReadStringWithLength({len})")
                    } else {
                        let arguments = self.requirements.create_string_arguments(requirements);

                        format!("{READER}.ReadValidatedStringWithLength({len}, {arguments})")
                    }
                }
            }
            TypeShape::String(StringEncoding::Utf16Le, requirements) => {
                let len_enc = self.resolve_utf16_le_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if requirements.is_any() {
                        format!("{READER}.ReadUtf16Le()")
                    } else {
                        let arguments = self.requirements.create_string_arguments(requirements);

                        format!("{READER}.ReadValidatedUtf16Le({arguments})")
                    }
                } else {
                    let units = Self::read_length_encoded(len_enc, typedef_schema::Length::ANY);

                    if requirements.is_any() {
                        format!("{READER}.ReadUtf16LeWithUnits({units})")
                    } else {
                        let arguments = self.requirements.create_string_arguments(requirements);

                        format!("{READER}.ReadValidatedUtf16LeWithUnits({units}, {arguments})")
                    }
                }
            }
            TypeShape::Bytes(length) => {
                let len_enc = self.resolve_length(*length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if length.is_any() {
                        format!("{READER}.ReadBytes()")
                    } else {
                        format!(
                            "{READER}.ReadValidatedBytes({})",
                            CsRequirementBuilder::create_length_arguments(*length)
                        )
                    }
                } else {
                    let len = Self::read_length_encoded(len_enc, typedef_schema::Length::ANY);

                    if length.is_any() || matches!(len_enc, LengthEncoding::Exact(_)) {
                        format!("{READER}.ReadBytesWithLength({len})")
                    } else {
                        format!(
                            "{READER}.ReadValidatedBytesWithLength({len}, {})",
                            CsRequirementBuilder::create_length_arguments(*length)
                        )
                    }
                }
            }
            TypeShape::Number(kind, bounds) => self.read_number_expression(*kind, bounds, shape),
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                format!("{}.Read({READER})", name.to_codec_class_name())
            }
            TypeShape::Nullable(inner) => {
                let value = self.read_expression(inner)?;

                format!(
                    "{READER}.ReadBool() ? ({}?){value} : null",
                    inner.to_cs_type()
                )
            }
            TypeShape::List(..) | TypeShape::Record { .. } => return None,
        })
    }

    pub fn read_value(&self, code: &mut CsCode, shape: &TypeShape<'_>, target: &str) {
        if let Some(value) = self.read_expression(shape) {
            code.write_line(format!("var {target} = {value};"));

            return;
        }

        match shape {
            TypeShape::List(item, length) => {
                let count = self.create_local("count");

                code.write_line(format!(
                    "var {count} = {};",
                    Self::read_length_encoded(self.resolve_length(*length), *length)
                ));

                match ListEncoding::resolve(item) {
                    ListEncoding::PackedBool => {
                        code.write_line(format!("var {target} = {READER}.ReadBoolList({count});"));
                    }
                    ListEncoding::PackedNullableBool => {
                        code.write_line(format!(
                            "var {target} = {READER}.ReadNullableBoolList({count});"
                        ));
                    }
                    ListEncoding::PresenceBitset => {
                        let TypeShape::Nullable(inner) = item.as_ref() else {
                            unreachable!("PresenceBitset is always Nullable");
                        };
                        let bits = self.create_local("bits");
                        let index = self.create_local("index");

                        code.write_line(format!(
                            "var {bits} = {READER}.ReadPresenceBits({count});"
                        ));
                        code.write_line(format!(
                            "var {target} = new global::System.Collections.Generic.List<{}>({count});",
                            item.to_cs_type()
                        ));
                        Self::write_item_loop(
                            code,
                            READER,
                            self.layout.requirements().requires(item),
                            format!("for (var {index} = 0; {index} < {count}; {index}++)"),
                            |code| {
                                code.write_block(
                                    format!(
                                        "if (({bits}[{index} >> 3] & (1 << ({index} & 7))) != 0)"
                                    ),
                                    |code| match self.read_expression(inner) {
                                        Some(value) => {
                                            code.write_line(format!("{target}.Add({value});"));
                                        }
                                        None => {
                                            let local = self.create_local("item");

                                            self.read_value(code, inner, &local);
                                            code.write_line(format!("{target}.Add({local});"));
                                        }
                                    },
                                );
                                code.write_block("else", |code| {
                                    code.write_line(format!("{target}.Add(null);"));
                                });
                            },
                        );
                    }
                    ListEncoding::Items => {
                        if !self.layout.requirements().requires(item)
                            && let Some(bulk) = Self::bulk_list_read_method(item)
                        {
                            code.write_line(format!("var {target} = {READER}.{bulk}({count});"));

                            return;
                        }

                        let index = self.create_local("index");

                        code.write_line(format!(
                            "var {target} = new global::System.Collections.Generic.List<{}>(global::System.Math.Min({count}, {READER}.UnreadLength));",
                            item.to_cs_type()
                        ));
                        Self::write_item_loop(
                            code,
                            READER,
                            self.layout.requirements().requires(item),
                            format!("for (var {index} = 0; {index} < {count}; {index}++)"),
                            |code| match self.read_expression(item) {
                                Some(value) => code.write_line(format!("{target}.Add({value});")),
                                None => {
                                    let local = self.create_local("item");

                                    self.read_value(code, item, &local);
                                    code.write_line(format!("{target}.Add({local});"));
                                }
                            },
                        );
                    }
                }
            }
            TypeShape::Record {
                key: key_shape,
                value: item,
                length,
            } => {
                let count = self.create_local("count");
                let index = self.create_local("index");
                let key = self.create_local("key");

                code.write_line(format!(
                    "var {target} = new global::System.Collections.Generic.Dictionary<{}, {}>();",
                    key_shape.to_cs_type(),
                    item.to_cs_type()
                ));
                code.write_line(format!(
                    "var {count} = {};",
                    Self::read_length_encoded(self.resolve_length(*length), *length)
                ));
                Self::write_item_loop(
                    code,
                    READER,
                    self.requires_entries(key_shape, item),
                    format!("for (var {index} = 0; {index} < {count}; {index}++)"),
                    |code| {
                        self.read_value(code, key_shape, &key);

                        let local = self.create_local("item");

                        self.read_value(code, item, &local);
                        code.write_line(format!("{target}[{key}] = {local};"));
                    },
                );
            }
            TypeShape::Nullable(inner) => {
                code.write_line(format!("{} {target} = null;", shape.to_cs_type()));
                code.write_block(format!("if ({READER}.ReadBool())"), |code| {
                    let local = self.create_local("value");

                    self.read_value(code, inner, &local);
                    code.write_line(format!("{target} = {local};"));
                });
            }
            _ => unreachable!("the other values are read by an expression"),
        }
    }

    fn create_flag_check(flags: &[String], bit: Bit) -> String {
        format!("({} & {}) != 0", flags[bit.unit], bit.mask)
    }
}
