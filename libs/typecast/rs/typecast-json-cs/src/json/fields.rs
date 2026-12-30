use typedef_cs::{CsCode, CsProperty, CsText, CsType, PropertyForm};
use typedef_schema::{FillSource, Name, TypeShape};

use super::{JsonCodec, READER, WRITER};

const SCOPE: &str = "scope";
const FIELD_PREFIX: &str = "field";

impl JsonCodec<'_> {
    pub(super) fn write_codec_fields(&self, code: &mut CsCode, properties: &[CsProperty<'_>]) {
        for property in properties {
            let shape = Self::resolve_codec_shape(property);

            code.write_line(format!(
                "private static readonly global::Typeport.Typecast.Json.Values.IJsonCodec<{}> {} = {};",
                shape.to_cs_type(),
                Self::to_codec_field(property),
                self.map_field_codec(&property.field.ty, shape)
            ));
        }
    }

    pub(super) fn write_object(&self, code: &mut CsCode, properties: &[CsProperty<'_>]) {
        code.write_line(format!("{WRITER}.BeginObject();"));

        for property in properties {
            match self.additions.resolve_field_minor(property.field) {
                0 => Self::write_entry(code, property),
                since => code.write_block(format!("if ({WRITER}.Minor >= {since})"), |code| {
                    Self::write_entry(code, property);
                }),
            }
        }

        code.write_line(format!("{WRITER}.EndObject();"));
    }

    fn write_entry(code: &mut CsCode, property: &CsProperty<'_>) {
        let key = format!("{WRITER}.WriteKey(\"{}\");", Self::to_key(property));
        let value = format!("value.{}", property.name);
        let codec = Self::to_codec_field(property);

        match property.form() {
            PropertyForm::Mandatory | PropertyForm::Nullable => {
                code.write_line(key);
                code.write_line(format!("{codec}.Write({WRITER}, {value});"));
            }
            PropertyForm::Optional => {
                let present = if property.inner().is_value_type() {
                    format!("{value}.Value")
                } else {
                    value.clone()
                };

                code.write_block(format!("if ({value} != null)"), |code| {
                    code.write_line(key);
                    code.write_line(format!("{codec}.Write({WRITER}, {present});"));
                });
            }
            PropertyForm::OptionalNullable => {
                code.write_block(format!("if ({value}.HasValue)"), |code| {
                    code.write_line(key);
                    code.write_line(format!("{codec}.Write({WRITER}, {value}.Value);"));
                });
            }
        }
    }

    /// Property order.
    pub(super) fn read_fields(
        &self,
        code: &mut CsCode,
        properties: &[CsProperty<'_>],
        name: &str,
    ) -> Vec<String> {
        code.write_line(format!("var {SCOPE} = {READER}.BeginObject();"));

        for property in properties {
            let local = Self::to_local(property);

            code.write_line(format!("{} {local} = default!;", property.format_type()));
            code.write_line(format!("var has{local} = false;"));
        }

        code.write_block(
            format!("while ({READER}.ReadNextKey(ref {SCOPE}, out var key))"),
            |code| {
                code.write_block("switch (key)", |code| {
                    for property in properties {
                        let local = Self::to_local(property);

                        let previous_key_case = property
                            .field
                            .to_json_previous_key()
                            .map(|previous_key| {
                                format!(" case {}:", previous_key.to_string_literal())
                            })
                            .unwrap_or_default();

                        code.write_block(
                            format!(
                                "case {}:{previous_key_case}",
                                Self::to_key(property).to_string_literal()
                            ),
                            |code| {
                                code.write_line(format!(
                                    "{local} = {};",
                                    Self::read_property(property)
                                ));
                                code.write_line(format!("has{local} = true;"));
                                code.write_line("break;");
                            },
                        );
                    }

                    code.write_block("default:", |code| {
                        code.write_block(format!("if ({READER}.RejectsUnknownFields)"), |code| {
                            code.write_line(format!(
                                "throw {READER}.FailUnknownField(key, {});",
                                name.to_string_literal()
                            ));
                        });
                        code.write_line(format!("{READER}.Skip();"));
                        code.write_line("break;");
                    });
                });
            },
        );

        for property in properties
            .iter()
            .filter(|property| property.field.fill.is_some())
        {
            self.write_fill(code, properties, property);
        }

        properties
            .iter()
            .map(|property| {
                let local = Self::to_local(property);

                if property.is_omittable() {
                    return format!("has{local} ? {local} : {}", property.format_absent());
                }

                code.write_block(format!("if (!has{local})"), |code| {
                    code.write_line(format!(
                        "throw {READER}.FailMissingField({SCOPE}.Offset, {});",
                        Self::to_key(property).to_string_literal()
                    ));
                });

                local
            })
            .collect()
    }

    fn write_fill(
        &self,
        code: &mut CsCode,
        properties: &[CsProperty<'_>],
        property: &CsProperty<'_>,
    ) {
        let local = Self::to_local(property);
        let map_literal = |literal| {
            let value = self
                .schema
                .resolve_value(literal, &property.field.ty)
                .expect("a fill literal has the field's type");

            property.format_value(&value)
        };
        let value = match property.field.fill.as_ref().expect("a fill field") {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(source) => {
                let source = properties
                    .iter()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");

                Self::to_local(source)
            }
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_property = properties
                    .iter()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source_local = Self::to_local(source_property);
                let mut cases: Vec<String> = values
                    .iter()
                    .map(|(from, to)| {
                        let from = self
                            .schema
                            .resolve_value(from, &source_property.field.ty)
                            .expect("a map key has the source field's type");

                        format!(
                            "{} => {}",
                            source_property.format_value(&from),
                            map_literal(to)
                        )
                    })
                    .collect();

                // A `bool` map has both values, so C# would report a default branch as unreachable (CS8510).
                if self.schema.resolve_shape(&source_property.field.ty) != TypeShape::Bool {
                    cases.push(
                        "_ => throw new global::System.InvalidOperationException(\"the fill map is not exhaustive\")"
                            .to_owned(),
                    );
                }

                format!("{source_local} switch {{ {} }}", cases.join(", "))
            }
        };

        code.write_block(format!("if (!has{local})"), |code| {
            if let FillSource::Copy(source) | FillSource::Map { field: source, .. } =
                property.field.fill.as_ref().expect("a fill field")
            {
                let source_property = properties
                    .iter()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source_local = Self::to_local(source_property);

                code.write_block(format!("if (!has{source_local})"), |code| {
                    code.write_line(format!(
                        "throw {READER}.FailMissingField({SCOPE}.Offset, {});",
                        Self::to_key(source_property).to_string_literal()
                    ));
                });
            }

            code.write_line(format!("{local} = {value};"));
            code.write_line(format!("has{local} = true;"));
        });
    }

    fn read_property(property: &CsProperty<'_>) -> String {
        let codec = Self::to_codec_field(property);

        match property.form() {
            PropertyForm::OptionalNullable => format!(
                "new global::Typeport.Typedef.Core.Values.Optional<{}?>({codec}.Read({READER}))",
                property.inner().to_cs_type()
            ),
            _ => format!("{codec}.Read({READER})"),
        }
    }

    fn resolve_codec_shape<'p>(property: &'p CsProperty<'_>) -> &'p TypeShape<'p> {
        match property.form() {
            PropertyForm::Mandatory | PropertyForm::Optional => property.inner(),
            PropertyForm::Nullable | PropertyForm::OptionalNullable => &property.shape,
        }
    }

    fn to_codec_field(property: &CsProperty<'_>) -> String {
        format!("Json{}Codec", property.name)
    }

    fn to_local(property: &CsProperty<'_>) -> String {
        format!(
            "{FIELD_PREFIX}{}",
            Name::from_snake(&property.field.name).to_pascal()
        )
    }

    fn to_key(property: &CsProperty<'_>) -> String {
        property.field.to_json_key()
    }
}
