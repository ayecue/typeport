mod fields;
mod values;

use typecast_cs::CsRequirementBuilder;
use typedef_cs::{CsCode, CsCodec, CsDeclarationBuilder, CsText, CsType};
use typedef_schema::{
    AdditionTable, ImportMinorTable, Member, Payload, Schema, TypeDeclaration, TypeKind, Variant,
};

pub const JSON_WRITER_PARAMETER: &str = "global::Typeport.Typecast.Json.Write.JsonWriter writer";
pub const JSON_READER_PARAMETER: &str = "global::Typeport.Typecast.Json.Read.JsonReader reader";
const WRITER: &str = "writer";
const READER: &str = "reader";
const JSON_ENCODE_UNAVAILABLE: &str = "throw new global::Typeport.Typecast.Json.Errors.JsonEncodeException(global::Typeport.Typecast.Json.Errors.JsonEncodeFailure.Unavailable);";

pub struct JsonCodec<'s> {
    schema: &'s Schema,
    additions: &'s AdditionTable,
    requirements: &'s CsRequirementBuilder<'s>,
    declarations: CsDeclarationBuilder<'s, 's>,
    import_minors: ImportMinorTable<'s>,
}

impl<'s> JsonCodec<'s> {
    pub fn new(
        schema: &'s Schema,
        additions: &'s AdditionTable,
        requirements: &'s CsRequirementBuilder<'s>,
    ) -> Self {
        Self {
            schema,
            additions,
            requirements,
            declarations: CsDeclarationBuilder::new(schema),
            import_minors: ImportMinorTable::new(schema, additions),
        }
    }

    fn find_declaration(&self, declaration: &TypeDeclaration) -> &'s TypeDeclaration {
        self.schema
            .find_declaration(&declaration.name)
            .expect("the schema declares every generated type")
    }

    fn find_variant(&self, union: &TypeDeclaration, variant: &Variant) -> &'s Variant {
        let TypeKind::Union(variants) = &self.find_declaration(union).kind else {
            unreachable!("`union` is a union");
        };

        variants
            .iter()
            .find(|candidate| candidate.name == variant.name)
            .expect("the union declares the variant")
    }

    fn write_variant_guard(&self, code: &mut CsCode, variant: &Variant) {
        if let since @ 1.. = self.additions.resolve_variant_minor(variant) {
            code.write_block(format!("if ({WRITER}.Minor < {since})"), |code| {
                code.write_line(JSON_ENCODE_UNAVAILABLE);
            });
        }
    }
}

impl CsCodec for JsonCodec<'_> {
    fn write_struct_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let declaration = self.find_declaration(declaration);
        let name = declaration.name.to_pascal_name();
        let properties = self.declarations.create_struct_properties(declaration);

        code.write_line("");
        self.write_codec_fields(code, &properties);
        code.write_line("");
        code.write_block(
            format!("public static void Write({JSON_WRITER_PARAMETER}, {name} value)"),
            |code| {
                self.write_object(code, &properties);
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({JSON_READER_PARAMETER})"),
            |code| {
                let arguments = self.read_fields(code, &properties, declaration.message_name());

                code.write_line(format!("return new {name}({});", arguments.join(", ")));
            },
        );
    }

    fn write_union_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let TypeKind::Union(variants) = &self.find_declaration(declaration).kind else {
            unreachable!("`declaration` is a union");
        };
        let name = declaration.name.to_pascal_name();

        code.write_line("");
        code.write_block(
            format!("public static void Write({JSON_WRITER_PARAMETER}, {name} value)"),
            |code| {
                code.write_block("switch (value)", |code| {
                    for variant in variants {
                        code.write_line(format!(
                            "case {name}.{} variant: {}.Write({WRITER}, variant); return;",
                            variant.name.to_pascal_name(),
                            variant.name.to_codec_class_name()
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
            format!("public static {name} Read({JSON_READER_PARAMETER})"),
            |code| {
                code.write_line(format!("var scope = {READER}.BeginObject();"));
                code.write_line(format!("{name}? value = null;"));
                code.write_block(
                    format!("while ({READER}.ReadNextKey(ref scope, out var key))"),
                    |code| {
                        code.write_block("if (value != null)", |code| {
                            code.write_line(format!("{READER}.Skip();"));
                            code.write_line("continue;");
                        });
                        code.write_block("switch (key)", |code| {
                            for variant in variants {
                                code.write_line(format!(
                                    "case {}: value = {}.Read({READER}); break;",
                                    declaration.to_item_text(&variant.name).to_string_literal(),
                                    variant.name.to_codec_class_name()
                                ));
                            }

                            code.write_line(format!(
                                "default: throw {READER}.FailUnknownVariant(key, {});",
                                declaration.name.to_string_literal()
                            ));
                        });
                    },
                );
                code.write_line(format!(
                    "return scope.Count == 1 && value != null ? value : throw {READER}.FailVariantCount(scope.Offset);"
                ));
            },
        );
    }

    fn write_variant_members(&self, code: &mut CsCode, union: &TypeDeclaration, variant: &Variant) {
        let variant = self.find_variant(union, variant);
        let variant_name = variant.name.to_pascal_name();
        let name = format!("{}.{variant_name}", union.name.to_pascal_name());
        let key = union.to_item_text(&variant.name).to_string_literal();

        code.write_line("");

        match &variant.payload {
            Payload::Unit => {}
            Payload::Value(ty) => {
                let shape = self.schema.resolve_shape(ty);

                code.write_line(format!(
                    "private static readonly global::Typeport.Typecast.Json.Values.IJsonCodec<{}> JsonValueCodec = {};",
                    shape.to_cs_type(),
                    self.map_field_codec(ty, &shape)
                ));
                code.write_line("");
            }
            Payload::Fields(fields) => {
                self.write_codec_fields(
                    code,
                    &self.declarations.create_properties(&variant_name, fields),
                );
                code.write_line("");
            }
        }

        code.write_block(
            format!("public static void Write({JSON_WRITER_PARAMETER}, {name} value)"),
            |code| {
                self.write_variant_guard(code, variant);
                code.write_line(format!("{WRITER}.BeginObject();"));
                code.write_line(format!("{WRITER}.WriteKey({key});"));

                match &variant.payload {
                    Payload::Unit => {
                        code.write_line(format!("{WRITER}.BeginObject();"));
                        code.write_line(format!("{WRITER}.EndObject();"));
                    }
                    Payload::Value(_) => {
                        code.write_line(format!("JsonValueCodec.Write({WRITER}, value.Value);"));
                    }
                    Payload::Fields(fields) => {
                        let properties = self.declarations.create_properties(&variant_name, fields);

                        self.write_object(code, &properties);
                    }
                }

                code.write_line(format!("{WRITER}.EndObject();"));
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({JSON_READER_PARAMETER})"),
            |code| match &variant.payload {
                Payload::Unit => {
                    self.read_fields(code, &[], &format!("{}.{}", union.name, variant.name));
                    code.write_line(format!("return new {name}();"));
                }
                Payload::Value(_) => {
                    code.write_line(format!("return new {name}(JsonValueCodec.Read({READER}));"));
                }
                Payload::Fields(fields) => {
                    let properties = self.declarations.create_properties(&variant_name, fields);
                    let arguments = self.read_fields(
                        code,
                        &properties,
                        &format!("{}.{}", union.name, variant.name),
                    );

                    code.write_line(format!("return new {name}({});", arguments.join(", ")));
                }
            },
        );
    }

    fn write_enumeration_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let TypeKind::Enumeration(members) = &self.find_declaration(declaration).kind else {
            unreachable!("`declaration` is an enumeration");
        };
        let name = declaration.name.to_pascal_name();
        let additions: Vec<String> = Member::resolve_values(members)
            .filter_map(
                |(value, member)| match self.additions.resolve_member_minor(member) {
                    0 => None,
                    since => Some(format!("[{value}u] = {since}")),
                },
            )
            .collect();
        let mut arguments = vec![
            "EnumType".to_owned(),
            "value => (uint)value".to_owned(),
            format!("value => ({name})value"),
        ];

        if !additions.is_empty() {
            arguments.push(format!(
                "additions: new global::System.Collections.Generic.Dictionary<uint, ushort> {{ {} }}",
                additions.join(", ")
            ));
        }

        if declaration.has_custom_item_text() {
            let texts: Vec<String> = Member::resolve_values(members)
                .map(|(value, member)| {
                    format!(
                        "[{value}u] = {}",
                        declaration.to_item_text(&member.name).to_string_literal()
                    )
                })
                .collect();

            arguments.push(format!(
                "texts: new global::System.Collections.Generic.Dictionary<uint, string> {{ {} }}",
                texts.join(", ")
            ));
        }

        let codec = format!("global::Typeport.Typecast.Json.Values.JsonEnumerationCodec<{name}>");

        code.write_line("");
        code.write_line(format!(
            "public static readonly {codec} Json = new {codec}({});",
            arguments.join(", ")
        ));
    }
}
