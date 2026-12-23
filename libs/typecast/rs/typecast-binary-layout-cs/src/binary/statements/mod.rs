mod length;
mod property;
mod range;

use std::cell::Cell;

pub use property::Property;
use typecast_binary_layout::{BinaryLayout, Bit, BlockPlan, FieldPlan, FieldValue, FieldsPlan};
use typecast_cs::CsRequirementBuilder;
use typedef_cs::{CsCode, CsLiteral, CsNumber, CsOwner, CsText, CsType, PropertyForm};
use typedef_schema::{FillSource, ImportMinorTable, StringEncoding, TypeRef, TypeShape};

use crate::BinaryLayoutCodec;

const WRITER: &str = "writer";
const READER: &str = "reader";

pub struct BinaryStatementBuilder<'p, 'd> {
    codec: &'p dyn BinaryLayoutCodec,
    layout: &'p BinaryLayout<'d>,
    requirements: CsRequirementBuilder<'p>,
    import_minors: ImportMinorTable<'d>,
    locals: Cell<usize>,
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

    fn write_in_field(
        &self,
        code: &mut CsCode,
        side: &str,
        position: usize,
        shape: &TypeShape<'_>,
        body: impl FnOnce(&mut CsCode),
    ) {
        if !self.layout.requirements().requires(shape) {
            body(code);

            return;
        }

        code.write_line(format!("{side}.Enter({position});"));
        body(code);
        code.write_line(format!("{side}.Exit();"));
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
        for unit in 0..block.flags.len() {
            let terms: Vec<String> = block
                .fields
                .iter()
                .flat_map(|field| {
                    Self::create_flag_terms(
                        &Property::new(self.layout.schema(), field, owner),
                        source,
                        unit,
                    )
                })
                .collect();

            let flags = (!terms.is_empty()).then(|| terms.join(" | "));

            code.write_line(self.codec.format_flags_write(flags.as_deref()));
        }

        for field in &block.fields {
            self.write_field(code, field, owner, source);
        }
    }

    fn create_flag_terms(property: &Property<'_, '_>, source: &str, unit: usize) -> Vec<String> {
        let access = format!("{source}.{}", property.cs.name);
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
            presence.present.map(|bit| (bit, present())),
            presence.non_null.map(|bit| (bit, non_null())),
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
            FieldValue::Flag(_) => return,
            FieldValue::Flatten { fields, .. } => {
                self.write_in_field(code, WRITER, field.position, &field.ty, |code| {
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

        self.write_in_field(code, WRITER, field.position, &field.ty, |code| {
            self.write_at_import_minor(code, WRITER, &field.field.ty, |code| match condition {
                None => self.write_value(code, ty, &value),
                Some(condition) => code.write_block(format!("if ({condition})"), |code| {
                    self.write_value(code, ty, &value);
                }),
            });
        });
    }

    pub fn write_value(&self, code: &mut CsCode, shape: &TypeShape<'_>, value: &str) {
        match shape {
            TypeShape::Bool => code.write_line(format!("{WRITER}.WriteBool({value});")),
            TypeShape::Char => code.write_line(format!("{WRITER}.WriteChar({value});")),
            TypeShape::String(encoding, requirements) => {
                let suffix = Self::string_method_suffix(*encoding);
                if requirements.is_any() {
                    code.write_line(format!("{WRITER}.Write{suffix}({value});"));
                } else {
                    let arguments = self.requirements.create_string_arguments(requirements);
                    code.write_line(format!(
                        "{WRITER}.WriteValidated{suffix}({value}, {arguments});"
                    ));
                }
            }
            TypeShape::Bytes(length) if !length.is_any() => code.write_line(format!(
                "{WRITER}.WriteValidatedBytes({value}, {});",
                CsRequirementBuilder::create_length_arguments(*length)
            )),
            TypeShape::Bytes(_) => code.write_line(format!("{WRITER}.WriteBytes({value});")),
            TypeShape::Number(kind, _) => {
                let value = match CsRequirementBuilder::resolve_bounds(*kind, shape) {
                    Some(bounds) => Self::generate_range_check(WRITER, *kind, value, &bounds),
                    None => value.to_owned(),
                };

                code.write_line(format!(
                    "{WRITER}.Write{}({value});",
                    kind.to_method_suffix()
                ));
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
                let local = self.create_local("item");

                code.write_line(format!("var {items} = {value};"));
                code.write_line(Self::write_length(&format!("{items}.Count"), *length));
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
            TypeShape::Record {
                key,
                value: item,
                length,
            } => {
                let record = self.create_local("record");
                let entry = self.create_local("entry");

                code.write_line(format!("var {record} = {value};"));
                code.write_line(Self::write_length(&format!("{record}.Count"), *length));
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

        locals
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
                let cases = values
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
                    .collect::<Vec<_>>()
                    .join(", ");

                format!(
                    "{source_local} switch {{ {cases}, _ => throw new global::System.InvalidOperationException(\"the fill map is not exhaustive\") }}"
                )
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
    ) -> Vec<String> {
        let flags: Vec<String> = block
            .flags
            .iter()
            .map(|mask| {
                let local = self.create_local("flags");

                code.write_line(format!("var {local} = {READER}.ReadFlags({mask});"));

                local
            })
            .collect();
        let mut locals = Vec::new();

        for field in &block.fields {
            if let FieldValue::Flatten { fields, .. } = &field.value {
                self.write_in_field(code, READER, field.position, &field.ty, |code| {
                    locals.extend(self.read_fields(code, fields, owner));
                });
                continue;
            }

            let property = Property::new(self.layout.schema(), field, owner);
            let local = Self::create_field_local(&property);

            self.write_in_field(code, READER, field.position, &field.ty, |code| {
                self.read_field(code, &property, &flags, &local, declares);
            });
            locals.push(local);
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

        if let FieldValue::Flag(bit) = property.plan.value {
            let flag = Self::create_flag_check(flags, bit);
            let value = match property.cs.form() {
                PropertyForm::Mandatory => flag,
                PropertyForm::Optional => format!(
                    "{} ? {flag} : (bool?)null",
                    Self::create_flag_check(flags, presence.present.expect("present"))
                ),
                PropertyForm::Nullable => format!(
                    "{} ? {flag} : (bool?)null",
                    Self::create_flag_check(flags, presence.non_null.expect("non-null"))
                ),
                PropertyForm::OptionalNullable => format!(
                    "{} ? new global::Typeport.Typedef.Core.Values.Optional<bool?>({} ? {flag} : (bool?)null) : default",
                    Self::create_flag_check(flags, presence.present.expect("present")),
                    Self::create_flag_check(flags, presence.non_null.expect("non-null"))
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
            unreachable!("flattened fields are read in their place");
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
                    Self::create_flag_check(flags, presence.present.expect("present"))
                ),
                |code| {
                    read_into(code, &|read| read);
                },
            ),
            PropertyForm::Nullable => code.write_block(
                format!(
                    "if ({})",
                    Self::create_flag_check(flags, presence.non_null.expect("non-null"))
                ),
                |code| {
                    read_into(code, &|read| read);
                },
            ),
            PropertyForm::OptionalNullable => code.write_block(
                format!(
                    "if ({})",
                    Self::create_flag_check(flags, presence.present.expect("present"))
                ),
                |code| {
                    code.write_block(
                        format!(
                            "if ({})",
                            Self::create_flag_check(flags, presence.non_null.expect("non-null"))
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

    fn string_method_suffix(encoding: StringEncoding) -> &'static str {
        match encoding {
            StringEncoding::Utf8 => "String",
            StringEncoding::Utf16Le => "Utf16Le",
        }
    }

    pub fn read_expression(&self, shape: &TypeShape<'_>) -> Option<String> {
        Some(match shape {
            TypeShape::Bool => format!("{READER}.ReadBool()"),
            TypeShape::Char => format!("{READER}.ReadChar()"),
            TypeShape::String(encoding, requirements) => {
                let suffix = Self::string_method_suffix(*encoding);
                if requirements.is_any() {
                    format!("{READER}.Read{suffix}()")
                } else {
                    let arguments = self.requirements.create_string_arguments(requirements);
                    format!("{READER}.ReadValidated{suffix}({arguments})")
                }
            }
            TypeShape::Bytes(length) if !length.is_any() => {
                format!(
                    "{READER}.ReadValidatedBytes({})",
                    CsRequirementBuilder::create_length_arguments(*length)
                )
            }
            TypeShape::Bytes(_) => format!("{READER}.ReadBytes()"),
            TypeShape::Number(kind, _) => {
                let value = format!("{READER}.Read{}()", kind.to_method_suffix());

                match CsRequirementBuilder::resolve_bounds(*kind, shape) {
                    Some(bounds) => Self::generate_range_check(READER, *kind, &value, &bounds),
                    None => value,
                }
            }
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
                let index = self.create_local("index");

                code.write_line(format!(
                    "var {target} = new global::System.Collections.Generic.List<{}>();",
                    item.to_cs_type()
                ));
                code.write_line(format!("var {count} = {};", Self::read_length(*length)));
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
                code.write_line(format!("var {count} = {};", Self::read_length(*length)));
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
