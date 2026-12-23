use std::cell::Cell;

use typecast_termbase_layout::{FieldPlan, FieldsPlan, TermbaseLayout, TypeContent, VariantPlan};
use typedef_cs::{CsCode, CsCodec, CsNumber, CsOwner, CsProperty, CsText, CsType};
use typedef_schema::{FillSource, TypeDeclaration, TypeShape, Value, Variant};

pub struct TermbaseCodec<'a> {
    layout: &'a TermbaseLayout<'a>,
    locals: Cell<usize>,
}

impl<'a> TermbaseCodec<'a> {
    const ERRORS: &'static str = "global::Typeport.Typecast.Binary.Errors";
    const READER: &'static str = "global::Typeport.Typecast.Termbase.Read.TermbaseReader";
    const WRITER: &'static str = "global::Typeport.Typecast.Termbase.Write.TermbaseWriter";

    pub fn new(layout: &'a TermbaseLayout<'a>) -> Self {
        Self {
            layout,
            locals: Cell::new(0),
        }
    }

    fn create_local(&self, base: &str) -> String {
        let index = self.locals.get();

        self.locals.set(index + 1);

        format!("{base}{index}")
    }

    fn create_owner(&self, name: String, fields: &FieldsPlan<'_>) -> CsOwner {
        CsOwner::new(
            self.layout.schema(),
            name,
            fields.fields().map(|field| field.field),
        )
    }

    fn find_variant_plan(&self, union: &TypeDeclaration, variant: &Variant) -> &'a VariantPlan<'a> {
        let Some(TypeContent::Union(variants)) =
            self.layout.find_type(&union.name).map(|plan| &plan.content)
        else {
            unreachable!("`union` is a union");
        };

        variants
            .iter()
            .find(|plan| plan.variant.name == variant.name)
            .expect("the layout has every variant")
    }

    fn write_fields(
        &self,
        code: &mut CsCode,
        fields: &FieldsPlan<'_>,
        owner: &CsOwner,
        source: &str,
    ) {
        for field in fields.fields() {
            let value = format!(
                "{source}.{}",
                CsProperty::new(self.layout.schema(), field.field, owner).name
            );

            let write = |code: &mut CsCode| {
                if field.is_unit_list {
                    code.write_line(format!("writer.WriteUnits({value});"));
                } else {
                    self.write_value(code, &field.ty, &value);
                }
            };

            if field.since == 0 {
                write(code);
            } else {
                code.write_block(format!("if (writer.Minor >= {})", field.since), write);
            }
        }
    }

    fn read_fields(
        &self,
        code: &mut CsCode,
        fields: &FieldsPlan<'_>,
        owner: &CsOwner,
    ) -> Vec<String> {
        fields
            .fields()
            .map(|field| {
                let property = CsProperty::new(self.layout.schema(), field.field, owner);
                let local = Self::to_local(&property);
                let read = |code: &mut CsCode| {
                    code.write_line(format!("reader.EnterField(\"{}\");", field.field.name));

                    let value = match (&field.ty, field.is_unit_list) {
                        (TypeShape::List(item, _), true) => {
                            let TypeShape::Number(kind, _) = **item else {
                                unreachable!("the layout checks unit lists");
                            };

                            format!("reader.ReadUnits{}()", kind.to_method_suffix())
                        }
                        (shape, _) => self.read_value(code, shape),
                    };

                    code.write_line(if field.since == 0 {
                        format!("{} {local} = {value};", field.ty.to_cs_type())
                    } else {
                        format!("{local} = {value};")
                    });
                    code.write_line("reader.Exit();");
                };

                if field.since == 0 {
                    read(code);
                } else {
                    let absent = self.format_absent_value(fields, field, &property, owner);

                    code.write_line(format!("{} {local};", field.ty.to_cs_type()));
                    code.write_block(format!("if (reader.Minor >= {})", field.since), read);
                    code.write_block("else", |code| {
                        code.write_line(format!("{local} = {absent};"));
                    });
                }

                local
            })
            .collect()
    }

    fn to_local(property: &CsProperty<'_>) -> String {
        format!("field{}", property.name)
    }

    /// The value of a field the data's minor doesn't have: its fill, else its default; the layout requires one.
    fn format_absent_value(
        &self,
        fields: &FieldsPlan<'_>,
        field: &FieldPlan<'_>,
        property: &CsProperty<'_>,
        owner: &CsOwner,
    ) -> String {
        let schema = self.layout.schema();
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.field.ty)
                .expect("a fill literal has the field's type");

            property.format_value(&value)
        };
        let find_source = |source: &str| {
            let source = fields
                .fields()
                .find(|candidate| candidate.field.name == source)
                .expect("a fill source is a field of the same struct");

            CsProperty::new(schema, source.field, owner)
        };

        match &field.field.fill {
            None => {
                assert!(
                    field.default.is_some(),
                    "the layout requires a default or a fill of a later minor's field"
                );

                property.format_absent()
            }
            Some(FillSource::Constant(literal)) => map_literal(literal),
            Some(FillSource::Copy(source)) => Self::to_local(&find_source(source)),
            Some(FillSource::Map {
                field: source,
                values,
            }) => {
                let source = find_source(source);

                if source.shape == TypeShape::Bool {
                    let find_value = |key: bool| {
                        values
                            .iter()
                            .find(|(from, _)| {
                                schema.resolve_value(from, &source.field.ty).ok()
                                    == Some(Value::Bool(key))
                            })
                            .map(|(_, to)| map_literal(to))
                            .expect("a map of a bool field maps both values")
                    };

                    return format!(
                        "({})({} ? {} : {})",
                        field.ty.to_cs_type(),
                        Self::to_local(&source),
                        find_value(true),
                        find_value(false)
                    );
                }

                let cases = values
                    .iter()
                    .map(|(from, to)| {
                        let from = schema
                            .resolve_value(from, &source.field.ty)
                            .expect("a map key has the source field's type");

                        format!("{} => {}", source.format_value(&from), map_literal(to))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");

                format!(
                    "{} switch {{ {cases}, _ => throw new global::System.InvalidOperationException(\"the fill map is not exhaustive\") }}",
                    Self::to_local(&source)
                )
            }
        }
    }

    fn write_value(&self, code: &mut CsCode, shape: &TypeShape<'_>, value: &str) {
        match shape {
            TypeShape::Bool => code.write_line(format!("writer.WriteBool({value});")),
            TypeShape::Number(kind, _) => {
                code.write_line(format!("writer.Write{}({value});", kind.to_method_suffix()));
            }
            TypeShape::String(..) => code.write_line(format!("writer.WriteString({value});")),
            TypeShape::Enumeration(name) | TypeShape::Struct(name) | TypeShape::Union(name) => {
                code.write_line(format!(
                    "{}.Write(writer, {value});",
                    name.to_codec_class_name()
                ));
            }
            TypeShape::List(item, _) => {
                let items = self.create_local("items");
                let local = self.create_local("item");

                code.write_line(format!("var {items} = {value};"));
                code.write_line(format!("writer.WriteLength({items}.Count);"));
                code.write_block(format!("foreach (var {local} in {items})"), |code| {
                    self.write_value(code, item, &local);
                });
            }
            TypeShape::Nullable(inner) => {
                let local = self.create_local("value");

                code.write_block(
                    format!("if ({value} is {} {local})", inner.to_cs_type()),
                    |code| {
                        code.write_line("writer.WriteBool(true);");
                        self.write_value(code, inner, &local);
                    },
                );
                code.write_block("else", |code| code.write_line("writer.WriteBool(false);"));
            }
            _ => unreachable!("the layout checks the field types"),
        }
    }

    fn read_value(&self, code: &mut CsCode, shape: &TypeShape<'_>) -> String {
        match shape {
            TypeShape::Bool => "reader.ReadBool()".to_owned(),
            TypeShape::Number(kind, _) => format!("reader.Read{}()", kind.to_method_suffix()),
            TypeShape::String(..) => "reader.ReadString()".to_owned(),
            TypeShape::Enumeration(name) | TypeShape::Struct(name) | TypeShape::Union(name) => {
                format!("{}.Read(reader)", name.to_codec_class_name())
            }
            TypeShape::List(item, _) => {
                let items = self.create_local("items");
                let count = self.create_local("count");
                let index = self.create_local("index");

                code.write_line(format!("var {count} = reader.ReadLength();"));
                code.write_line(format!(
                    "var {items} = new global::System.Collections.Generic.List<{}>(global::System.Math.Min({count}, reader.UnreadValues));",
                    item.to_cs_type()
                ));
                code.write_block(
                    format!("for (var {index} = 0; {index} < {count}; {index}++)"),
                    |code| {
                        code.write_line(format!("reader.EnterItem({index});"));

                        let value = self.read_value(code, item);

                        code.write_line(format!("{items}.Add({value});"));
                        code.write_line("reader.Exit();");
                    },
                );

                items
            }
            TypeShape::Nullable(inner) => {
                let local = self.create_local("value");

                code.write_line(format!("{} {local} = null;", shape.to_cs_type()));
                code.write_block("if (reader.ReadBool())", |code| {
                    let value = self.read_value(code, inner);

                    code.write_line(format!("{local} = {value};"));
                });

                local
            }
            _ => unreachable!("the layout checks the field types"),
        }
    }
}

impl CsCodec for TermbaseCodec<'_> {
    fn write_struct_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let fields = self.layout.find_struct_fields(&declaration.name);
        let name = declaration.name.to_pascal_name();
        let owner = self.create_owner(name.clone(), fields);

        code.write_line("");
        code.write_block(
            format!(
                "public static void Write({} writer, {name} value)",
                Self::WRITER
            ),
            |code| {
                self.locals.set(0);
                self.write_fields(code, fields, &owner, "value");
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({} reader)", Self::READER),
            |code| {
                self.locals.set(0);

                let locals = self.read_fields(code, fields, &owner);

                code.write_line(format!("return new {name}({});", locals.join(", ")));
            },
        );
    }

    fn write_union_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let Some(TypeContent::Union(variants)) = self
            .layout
            .find_type(&declaration.name)
            .map(|plan| &plan.content)
        else {
            unreachable!("`declaration` is a union");
        };
        let name = declaration.name.to_pascal_name();
        let errors = Self::ERRORS;

        code.write_line("");
        code.write_block(
            format!(
                "public static void Write({} writer, {name} value)",
                Self::WRITER
            ),
            |code| {
                code.write_block("switch (value)", |code| {
                    for variant in variants {
                        code.write_line(format!(
                            "case {name}.{} variant: {}.Write(writer, variant); return;",
                            variant.variant.name.to_pascal_name(),
                            variant.variant.name.to_codec_class_name()
                        ));
                    }

                    code.write_line(
                        "default: throw new global::System.ArgumentNullException(nameof(value));",
                    );
                });
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({} reader)", Self::READER),
            |code| {
                code.write_line("var index = reader.ReadU32();");
                code.write_block("try", |code| {
                    code.write_block("switch (index)", |code| {
                        for variant in variants {
                            code.write_line(format!(
                                "case {}: return {}.Read(reader);",
                                variant.index,
                                variant.variant.name.to_codec_class_name()
                            ));
                        }

                        code.write_line(format!(
                            "default: throw new {errors}.DecodeException($\"no variant {{index}} of `{name}`\");"
                        ));
                    });
                });
                code.write_block("catch (global::Typeport.Typecast.Termbase.FieldException error)", |code| {
                    code.write_line("throw error.WithVariant(index);");
                });
            },
        );
    }

    fn write_variant_members(&self, code: &mut CsCode, union: &TypeDeclaration, variant: &Variant) {
        let plan = self.find_variant_plan(union, variant);
        let owner = self.create_owner(variant.name.to_pascal_name(), &plan.fields);
        let name = format!(
            "{}.{}",
            union.name.to_pascal_name(),
            variant.name.to_pascal_name()
        );

        code.write_line("");
        code.write_block(
            format!(
                "public static void Write({} writer, {name} value)",
                Self::WRITER
            ),
            |code| {
                self.locals.set(0);

                if plan.since > 0 {
                    code.write_block(format!("if (writer.Minor < {})", plan.since), |code| {
                        code.write_line(format!(
                            "throw writer.CreateUnavailableException(\"{}.{}\", {});",
                            union.name, variant.name, plan.since
                        ));
                    });
                }

                code.write_line(format!("writer.WriteU32({});", plan.index));
                self.write_fields(code, &plan.fields, &owner, "value");
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({} reader)", Self::READER),
            |code| {
                self.locals.set(0);

                let locals = self.read_fields(code, &plan.fields, &owner);

                code.write_line(format!("return new {name}({});", locals.join(", ")));
            },
        );
    }

    fn write_enumeration_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let Some(TypeContent::Enumeration(members)) = self
            .layout
            .find_type(&declaration.name)
            .map(|plan| &plan.content)
        else {
            unreachable!("`declaration` is an enumeration");
        };
        let name = declaration.name.to_pascal_name();

        code.write_line("");
        code.write_block(
            format!(
                "public static void Write({} writer, {name} value)",
                Self::WRITER
            ),
            |code| {
                for member in members.iter().filter(|member| member.since > 0) {
                    code.write_block(
                        format!(
                            "if (value == {name}.{} && writer.Minor < {})",
                            member.member.name.to_pascal_name(),
                            member.since
                        ),
                        |code| {
                            code.write_line(format!(
                                "throw writer.CreateUnavailableException(\"{}.{}\", {});",
                                declaration.name, member.member.name, member.since
                            ));
                        },
                    );
                }

                code.write_line("writer.WriteU32((uint)value);");
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({} reader)", Self::READER),
            |code| {
                code.write_line("var value = reader.ReadU32();");
                code.write_block("switch (value)", |code| {
                    let cases: Vec<String> = members
                        .iter()
                        .map(|member| format!("case {}:", member.value))
                        .collect();

                    code.write_line(format!("{} return ({name})value;", cases.join(" ")));
                    code.write_line(format!(
                        "default: throw reader.CreateException($\"is {{value}}, not a member of `{}`\");",
                        declaration.name
                    ));
                });
            },
        );
    }
}
