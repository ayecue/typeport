mod fields;
mod values;

use oxc_ast::ast::{ClassElement, Expression, Statement};
use oxc_span::SPAN;
use typecast_ts::TsRequirementBuilder;
use typedef_schema::{
    AdditionTable, ImportMinorTable, Member, Payload, Schema, TypeDeclaration, TypeKind, Variant,
};
use typedef_ts::{
    BODY_SYMBOL, ClassMemberModifiers, Parameter, RuntimeSymbol, Ts, TsCodec, VALUE_PROPERTY,
};

pub const TYPECAST_JSON: &str = "@typeport/typecast-json";
pub const JSON_WRITER: RuntimeSymbol = RuntimeSymbol::new_value(TYPECAST_JSON, "JsonWriter");
pub const JSON_READER: RuntimeSymbol = RuntimeSymbol::new_value(TYPECAST_JSON, "JsonReader");
const JSON_STRUCT: RuntimeSymbol = RuntimeSymbol::new_value(TYPECAST_JSON, "JsonStruct");
const JSON_UNION: RuntimeSymbol = RuntimeSymbol::new_value(TYPECAST_JSON, "JsonUnion");
const JSON_FIELDS: &str = "jsonFields";
const JSON_STRUCT_PROPERTY: &str = "jsonStruct";
const JSON_UNION_PROPERTY: &str = "jsonUnion";
const JSON_ADDITIONS: &str = "jsonAdditions";
const JSON_TEXTS: &str = "jsonTexts";
const WRITE_JSON: &str = "writeJson";
const READ_JSON: &str = "readJson";
const READ_JSON_VARIANT: &str = "readJsonVariant";
const WRITER: &str = "writer";
const READER: &str = "reader";
const PAYLOAD: &str = "payload";

pub struct JsonCodec<'t, 'a> {
    ts: &'t Ts<'a>,
    schema: &'t Schema,
    additions: &'t AdditionTable,
    requirements: &'t TsRequirementBuilder<'t, 'a>,
    import_minors: ImportMinorTable<'t>,
}

impl<'t, 'a> JsonCodec<'t, 'a> {
    pub fn new(
        ts: &'t Ts<'a>,
        schema: &'t Schema,
        additions: &'t AdditionTable,
        requirements: &'t TsRequirementBuilder<'t, 'a>,
    ) -> Self {
        Self {
            ts,
            schema,
            additions,
            requirements,
            import_minors: ImportMinorTable::new(schema, additions),
        }
    }

    fn create_writer_parameter(&self) -> Parameter<'a> {
        Parameter::new(
            WRITER,
            self.ts
                .create_type(self.ts.import_runtime(JSON_WRITER), Vec::new()),
        )
    }

    fn create_reader_parameter(&self, name: &'static str) -> Parameter<'a> {
        Parameter::new(
            name,
            self.ts
                .create_type(self.ts.import_runtime(JSON_READER), Vec::new()),
        )
    }

    fn body(&self) -> Expression<'a> {
        self.ts.create_index(
            self.ts.create_this(),
            self.ts.create_id(self.ts.import_runtime(BODY_SYMBOL)),
        )
    }

    fn write_json(
        &self,
        body: Expression<'a>,
        modifiers: ClassMemberModifiers,
    ) -> ClassElement<'a> {
        let ts = self.ts;

        ts.create_method(
            SPAN,
            WRITE_JSON,
            vec![self.create_writer_parameter()],
            ts.create_void_type(),
            vec![ts.create_expression_statement(body)],
            modifiers,
        )
    }

    fn create_read_method(
        &self,
        name: &str,
        parameter: &'static str,
        class: &str,
        body: Vec<Statement<'a>>,
    ) -> ClassElement<'a> {
        let ts = self.ts;

        ts.create_method(
            SPAN,
            name,
            vec![self.create_reader_parameter(parameter)],
            ts.create_type(class, Vec::new()),
            body,
            ClassMemberModifiers::STATIC,
        )
    }

    fn generate_json_struct(&self, class: &str, name: &str) -> ClassElement<'a> {
        let ts = self.ts;

        ts.create_property(
            SPAN,
            JSON_STRUCT_PROPERTY,
            Some(ts.create_type(
                ts.import_runtime(JSON_STRUCT),
                vec![ts.create_type(class, Vec::new())],
            )),
            Some(ts.create_new(
                ts.create_id(ts.import_runtime(JSON_STRUCT)),
                vec![ts.create_this(), ts.create_string_literal(name)],
            )),
            ClassMemberModifiers::STATIC_READONLY,
        )
    }

    fn create_struct_member(&self, class: &str) -> Expression<'a> {
        self.ts
            .create_member(self.ts.create_path(class), JSON_STRUCT_PROPERTY)
    }

    fn create_union_member(&self, union: &str) -> Expression<'a> {
        self.ts
            .create_member(self.ts.create_path(union), JSON_UNION_PROPERTY)
    }

    fn create_added_minor_argument(&self, variant: &Variant) -> Option<Expression<'a>> {
        match self.additions.resolve_variant_minor(variant) {
            0 => None,
            minor => Some(self.ts.create_number_literal(minor)),
        }
    }

    fn generate_variant_payload_members(
        &self,
        union: &str,
        class: &str,
        text: &str,
        variant: &Variant,
    ) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let name = ts.create_string_literal(text);
        let added_minor_argument = self.create_added_minor_argument(variant);

        match &variant.payload {
            Payload::Unit => vec![
                self.write_json(
                    ts.create_method_call(
                        self.create_union_member(union),
                        "writeUnit",
                        [ts.create_id(WRITER), name]
                            .into_iter()
                            .chain(added_minor_argument)
                            .collect(),
                    ),
                    ClassMemberModifiers::OVERRIDE,
                ),
                self.create_read_method(
                    READ_JSON_VARIANT,
                    PAYLOAD,
                    class,
                    vec![
                        ts.create_expression_statement(ts.create_method_call(
                            self.create_union_member(union),
                            "readUnit",
                            vec![
                                ts.create_id(PAYLOAD),
                                ts.create_string_literal(&variant.name),
                            ],
                        )),
                        ts.create_return(Some(ts.create_new(ts.create_path(class), Vec::new()))),
                    ],
                ),
            ],
            Payload::Value(ty) => {
                let shape = self.schema.resolve_shape(ty);
                let value = ts.create_member(self.body(), VALUE_PROPERTY);

                vec![
                    self.write_json(
                        ts.create_method_call(
                            self.create_union_member(union),
                            "writeValue",
                            [ts.create_id(WRITER), name, self.map_field_codec(ty), value]
                                .into_iter()
                                .chain(added_minor_argument)
                                .collect(),
                        ),
                        ClassMemberModifiers::OVERRIDE,
                    ),
                    self.create_read_method(
                        READ_JSON_VARIANT,
                        PAYLOAD,
                        class,
                        vec![ts.create_return(Some(ts.create_new(
                            ts.create_path(class),
                            vec![ts.create_object(vec![(
                                VALUE_PROPERTY,
                                ts.create_method_call(
                                    self.map_codec(&shape),
                                    "read",
                                    vec![ts.create_id(PAYLOAD)],
                                ),
                            )])],
                        )))],
                    ),
                ]
            }
            Payload::Fields(fields) => {
                let fields: Vec<_> = fields.iter().collect();

                vec![
                    self.generate_json_fields(&fields),
                    self.generate_json_struct(class, class),
                    self.write_json(
                        ts.create_method_call(
                            self.create_union_member(union),
                            "writeFields",
                            [
                                ts.create_id(WRITER),
                                name,
                                self.create_struct_member(class),
                                self.body(),
                            ]
                            .into_iter()
                            .chain(added_minor_argument)
                            .collect(),
                        ),
                        ClassMemberModifiers::OVERRIDE,
                    ),
                    self.create_read_method(
                        READ_JSON_VARIANT,
                        PAYLOAD,
                        class,
                        vec![ts.create_return(Some(ts.create_method_call(
                            self.create_struct_member(class),
                            "read",
                            vec![ts.create_id(PAYLOAD)],
                        )))],
                    ),
                ]
            }
        }
    }
}

impl<'a> TsCodec<'a> for JsonCodec<'_, 'a> {
    fn generate_struct_members(&self, declaration: &TypeDeclaration) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let name = &declaration.name;
        let fields = self.schema.resolve_struct_fields(declaration);

        vec![
            self.generate_json_fields(&fields),
            self.generate_json_struct(name, declaration.message_name()),
            self.write_json(
                ts.create_method_call(
                    self.create_struct_member(name),
                    "write",
                    vec![
                        ts.create_id(WRITER),
                        if fields.is_empty() {
                            ts.create_object(vec![])
                        } else {
                            self.body()
                        },
                    ],
                ),
                ClassMemberModifiers::NONE,
            ),
            self.create_read_method(
                READ_JSON,
                READER,
                name,
                vec![ts.create_return(Some(ts.create_method_call(
                    self.create_struct_member(name),
                    "read",
                    vec![ts.create_id(READER)],
                )))],
            ),
        ]
    }

    fn generate_union_members(&self, declaration: &TypeDeclaration) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let name = &declaration.name;
        let TypeKind::Union(variants) = &declaration.kind else {
            unreachable!("`declaration` is a union");
        };
        let texts: Vec<String> = variants
            .iter()
            .map(|variant| declaration.to_item_text(&variant.name))
            .collect();
        let readers = variants
            .iter()
            .zip(&texts)
            .map(|(variant, text)| {
                let class = format!("{name}.{}", variant.name);

                (
                    text.as_str(),
                    ts.create_arrow(
                        PAYLOAD,
                        ts.create_method_call(
                            ts.create_path(&class),
                            READ_JSON_VARIANT,
                            vec![ts.create_id(PAYLOAD)],
                        ),
                    ),
                )
            })
            .collect();

        vec![
            ts.create_property(
                SPAN,
                JSON_UNION_PROPERTY,
                Some(ts.create_type(
                    ts.import_runtime(JSON_UNION),
                    vec![ts.create_type(name, Vec::new())],
                )),
                Some(ts.create_generic_new(
                    ts.create_id(ts.import_runtime(JSON_UNION)),
                    vec![ts.create_type(name, Vec::new())],
                    vec![
                        ts.create_string_literal(name),
                        ts.create_thunk(ts.create_text_keyed_object(readers)),
                    ],
                )),
                ClassMemberModifiers::STATIC_READONLY,
            ),
            ts.create_abstract_method(
                WRITE_JSON,
                vec![self.create_writer_parameter()],
                ts.create_void_type(),
            ),
            self.create_read_method(
                READ_JSON,
                READER,
                name,
                vec![ts.create_return(Some(ts.create_method_call(
                    self.create_union_member(name),
                    "read",
                    vec![ts.create_id(READER)],
                )))],
            ),
        ]
    }

    fn generate_variant_members(
        &self,
        union: &TypeDeclaration,
        variant: &Variant,
    ) -> Vec<ClassElement<'a>> {
        self.generate_variant_payload_members(
            &union.name,
            &format!("{}.{}", union.name, variant.name),
            &union.to_item_text(&variant.name),
            variant,
        )
    }

    fn generate_enumeration_functions(&self, declaration: &TypeDeclaration) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let TypeKind::Enumeration(members) = &declaration.kind else {
            unreachable!("`declaration` is an enumeration");
        };
        let additions: Vec<Expression<'a>> = Member::resolve_values(members)
            .filter_map(
                |(value, member)| match self.additions.resolve_member_minor(member) {
                    0 => None,
                    minor => Some(ts.create_array_literal(vec![
                        ts.create_number_literal(value),
                        ts.create_number_literal(minor),
                    ])),
                },
            )
            .collect();
        let mut functions = Vec::new();

        if !additions.is_empty() {
            functions.push(ts.create_exported_typed_const(
                SPAN,
                JSON_ADDITIONS,
                Some(ts.create_global_type(
                    "ReadonlyMap",
                    vec![ts.create_number_type(), ts.create_number_type()],
                )),
                ts.create_new(
                    ts.create_global("Map"),
                    vec![ts.create_array_literal(additions)],
                ),
            ));
        }

        if declaration.has_custom_item_text() {
            let texts = Member::resolve_values(members)
                .map(|(value, member)| {
                    ts.create_array_literal(vec![
                        ts.create_number_literal(value),
                        ts.create_string_literal(&declaration.to_item_text(&member.name)),
                    ])
                })
                .collect();

            functions.push(ts.create_exported_typed_const(
                SPAN,
                JSON_TEXTS,
                Some(ts.create_global_type(
                    "ReadonlyMap",
                    vec![ts.create_number_type(), ts.create_string_type()],
                )),
                ts.create_new(
                    ts.create_global("Map"),
                    vec![ts.create_array_literal(texts)],
                ),
            ));
        }

        functions
    }
}
