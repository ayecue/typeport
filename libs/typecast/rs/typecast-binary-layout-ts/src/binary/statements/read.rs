use oxc_ast::ast::{BinaryOperator, Expression, Statement};
use typecast_binary_layout::{Bit, BlockPlan, FieldPlan, FieldValue, FieldsPlan};
use typedef_schema::{FillSource, Length, Name, StringEncoding, TypeShape};
use typedef_ts::TsName;

use super::{BinaryStatementBuilder, Side};

const FLAGS: &str = "flags";
const VALUE: &str = "value";
const ITEM: &str = "item";
const KEY: &str = "key";
const COUNT: &str = "count";
const PUSH: &str = "push";
const SET_OBJECT_PROPERTY: &str = "setObjectProperty";
const MAP: &str = "Map";
const MAP_SET: &str = "set";
const READ: &str = "read";

pub struct FieldBinding {
    pub property: String,
    pub local: String,
}

impl<'a> BinaryStatementBuilder<'_, 'a> {
    pub fn read_fields(&self, fields: &FieldsPlan<'_>) -> (Vec<Statement<'a>>, Vec<FieldBinding>) {
        let ts = self.ts;
        let mut statements = Vec::new();
        let mut bindings = Vec::new();

        for block in &fields.blocks {
            if block.since == 0 {
                let (read_statements, block_fields) = self.read_block(block);

                statements.extend(read_statements);
                bindings.extend(block_fields);
                continue;
            }

            let (read_statements, block_fields) = self.read_block_into(block);

            for plan in &block.fields {
                let local = plan.field.name.to_local_name();
                let type_and_value = if plan.field.fill.is_some() {
                    (
                        self.types.map_type(&plan.ty),
                        self.create_fill_value(fields, plan),
                    )
                } else {
                    match &plan.default {
                        Some(default) => (
                            self.types.map_type(&plan.ty),
                            self.types.map_value(default, &plan.ty),
                        ),
                        None => (
                            ts.create_union_type(vec![
                                self.types.map_type(&plan.ty),
                                ts.create_undefined_type(),
                            ]),
                            ts.create_undefined_literal(),
                        ),
                    }
                };

                statements.push(ts.create_let(&local, type_and_value.0, type_and_value.1));
            }

            statements.push(ts.create_if(
                self.create_reader_minor_check(block.since),
                read_statements,
                None,
            ));
            bindings.extend(block_fields);
        }

        (statements, bindings)
    }

    fn create_fill_value(&self, fields: &FieldsPlan<'_>, field: &FieldPlan<'_>) -> Expression<'a> {
        let ts = self.ts;
        let schema = self.layout.schema();
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.field.ty)
                .expect("a fill literal has the field's type");

            self.types.map_value(&value, &field.ty)
        };

        match field.field.fill.as_ref().expect("a fill field") {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(source) => ts.create_id(&source.to_local_name()),
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_field = fields
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct")
                    .field;
                let source_shape = schema.resolve_shape(&source_field.ty);
                let ((_, last), prior) = values.split_last().expect("a map has values");

                prior
                    .iter()
                    .rev()
                    .fold(map_literal(last), |alternate, (from, to)| {
                        let from = schema
                            .resolve_value(from, &source_field.ty)
                            .expect("a map key has the source field's type");
                        let pattern = self.types.map_value(&from, &source_shape);

                        ts.create_conditional(
                            ts.create_binary(
                                ts.create_id(&source.to_local_name()),
                                BinaryOperator::StrictEquality,
                                pattern,
                            ),
                            map_literal(to),
                            alternate,
                        )
                    })
            }
        }
    }

    fn read_block(&self, block: &BlockPlan<'_>) -> (Vec<Statement<'a>>, Vec<FieldBinding>) {
        let mut statements = Vec::new();
        let flags = self.read_flags(block, &mut statements);
        let mut fields = Vec::new();

        for field in &block.fields {
            if let FieldValue::Flatten {
                fields: inner_plan, ..
            } = &field.value
            {
                let (read_statements, inner_fields) = self.read_fields(inner_plan);

                statements.extend(self.wrap_in_field(
                    Side::Reader,
                    field.position,
                    &field.ty,
                    read_statements,
                ));
                fields.extend(inner_fields);
                continue;
            }

            let local = field.field.name.to_local_name();
            let read_statements = self.read_field(field, &flags, &local);

            statements.extend(self.wrap_in_field(
                Side::Reader,
                field.position,
                &field.ty,
                read_statements,
            ));
            fields.push(FieldBinding {
                property: field.field.name.to_property_name(),
                local,
            });
        }

        (statements, fields)
    }

    fn read_block_into(&self, block: &BlockPlan<'_>) -> (Vec<Statement<'a>>, Vec<FieldBinding>) {
        let ts = self.ts;
        let mut statements = Vec::new();
        let flags = self.read_flags(block, &mut statements);
        let mut fields = Vec::new();

        for field in &block.fields {
            let local = field.field.name.to_local_name();
            let value_local = self.create_local(VALUE);
            let read_statements = self.read_field(field, &flags, &value_local);

            statements.extend(self.wrap_in_field(
                Side::Reader,
                field.position,
                &field.ty,
                read_statements,
            ));
            statements.push(ts.create_expression_statement(
                ts.create_assignment(ts.create_id(&local), ts.create_id(&value_local)),
            ));
            fields.push(FieldBinding {
                property: field.field.name.to_property_name(),
                local,
            });
        }

        (statements, fields)
    }

    fn read_flags(
        &self,
        block: &BlockPlan<'_>,
        statements: &mut Vec<Statement<'a>>,
    ) -> Vec<String> {
        let ts = self.ts;

        block
            .flags
            .iter()
            .map(|mask| {
                let local = self.create_local(FLAGS);

                statements.push(ts.create_const(
                    &local,
                    None,
                    self.create_reader_call("readFlags", vec![ts.create_number_literal(*mask)]),
                ));

                local
            })
            .collect()
    }

    fn read_field(
        &self,
        field: &FieldPlan<'_>,
        flags: &[String],
        local: &str,
    ) -> Vec<Statement<'a>> {
        let statements = self.read_field_value(field, flags, local);

        match field.value {
            FieldValue::Value(_) => {
                self.wrap_at_import_minor(Side::Reader, &field.field.ty, statements)
            }
            FieldValue::Flag(_) | FieldValue::Flatten { .. } => statements,
        }
    }

    fn read_field_value(
        &self,
        field: &FieldPlan<'_>,
        flags: &[String],
        local: &str,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let (value, ty) = match &field.value {
            FieldValue::Flag(bit) => (Some(self.create_flag_check(flags, *bit)), None),
            FieldValue::Value(ty) => (self.read_expression(ty), Some(ty)),
            FieldValue::Flatten { .. } => unreachable!("`read_block` reads flattened fields"),
        };
        let Some(value) = value else {
            return ty.map_or_else(Vec::new, |ty| {
                self.read_field_statements(field, ty, flags, local)
            });
        };
        let value = match field.presence.non_null {
            Some(bit) => ts.create_conditional(
                self.create_flag_check(flags, bit),
                value,
                ts.create_null_literal(),
            ),
            None => value,
        };
        let value = match field.presence.present {
            Some(bit) => ts.create_conditional(
                self.create_flag_check(flags, bit),
                value,
                ts.create_undefined_literal(),
            ),
            None => value,
        };

        vec![ts.create_const(local, None, value)]
    }

    fn read_field_statements(
        &self,
        field: &FieldPlan<'_>,
        ty: &TypeShape<'_>,
        flags: &[String],
        local: &str,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;

        if field.presence.is_required() {
            return self.read_value(ty, local);
        }

        let mut type_list = vec![self.types.map_type(ty)];
        let mut initial_value = ts.create_undefined_literal();

        if field.presence.non_null.is_some() {
            type_list.push(ts.create_null_type());
            initial_value = ts.create_null_literal();
        }

        if field.presence.present.is_some() {
            type_list.push(ts.create_undefined_type());
            initial_value = ts.create_undefined_literal();
        }

        let read = |presence: Option<Bit>| {
            let value = self.create_local(VALUE);
            let mut statements = self.read_value(ty, &value);

            statements.push(ts.create_expression_statement(
                ts.create_assignment(ts.create_id(local), ts.create_id(&value)),
            ));

            match presence {
                Some(bit) => {
                    let else_statements = field.presence.present.is_some().then(|| {
                        vec![ts.create_expression_statement(
                            ts.create_assignment(ts.create_id(local), ts.create_null_literal()),
                        )]
                    });

                    vec![ts.create_if(
                        self.create_flag_check(flags, bit),
                        statements,
                        else_statements,
                    )]
                }
                None => statements,
            }
        };
        let non_null_statements = read(field.presence.non_null);
        let mut statements =
            vec![ts.create_let(local, ts.create_union_type(type_list), initial_value)];

        match field.presence.present {
            Some(bit) => {
                statements.push(ts.create_if(
                    self.create_flag_check(flags, bit),
                    non_null_statements,
                    None,
                ));
            }
            None => statements.extend(non_null_statements),
        }

        statements
    }

    pub fn read_expression(&self, ty: &TypeShape<'_>) -> Option<Expression<'a>> {
        let ts = self.ts;

        Some(match ty {
            TypeShape::Bool => self.create_reader_call("readBool", Vec::new()),
            TypeShape::Char => self.create_reader_call("readChar", Vec::new()),
            TypeShape::String(encoding, requirements) => {
                let method = match (encoding, requirements.is_any()) {
                    (StringEncoding::Utf8, true) => "readString",
                    (StringEncoding::Utf8, false) => "readValidatedString",
                    (StringEncoding::Utf16Le, true) => "readUtf16Le",
                    (StringEncoding::Utf16Le, false) => "readValidatedUtf16Le",
                };
                let arguments = if requirements.is_any() {
                    Vec::new()
                } else {
                    self.requirements.create_string_arguments(requirements)
                };

                self.create_reader_call(method, arguments)
            }
            TypeShape::Bytes(length) if !length.is_any() => self.create_reader_call(
                "readValidatedBytes",
                self.requirements.create_length_arguments(*length),
            ),
            TypeShape::Bytes(_) => self.create_reader_call("readBytes", Vec::new()),
            TypeShape::Number(kind, _) => {
                let value = self.create_reader_call(
                    &format!("read{}", Name::from_snake(kind.keyword()).to_pascal()),
                    Vec::new(),
                );

                match self.requirements.create_bound_arguments(ty) {
                    Some(mut bounds) => {
                        bounds.insert(0, value);

                        self.create_reader_call("validateRange", bounds)
                    }
                    None => value,
                }
            }
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => ts
                .create_method_call(
                    ts.create_path(&self.codec_name(name)),
                    READ,
                    vec![ts.create_id(super::READER)],
                ),
            TypeShape::Nullable(inner) => ts.create_conditional(
                self.create_reader_call("readBool", Vec::new()),
                self.read_expression(inner)?,
                ts.create_null_literal(),
            ),
            TypeShape::List(..) | TypeShape::Record { .. } => return None,
        })
    }

    fn read_length(&self, length: Length) -> Expression<'a> {
        if length.is_any() {
            return self.create_reader_call("readLength", Vec::new());
        }

        self.create_reader_call(
            "readValidatedLength",
            self.requirements.create_length_arguments(length),
        )
    }

    pub fn read_value(&self, ty: &TypeShape<'_>, target: &str) -> Vec<Statement<'a>> {
        let ts = self.ts;

        if let Some(value) = self.read_expression(ty) {
            return vec![ts.create_const(target, None, value)];
        }

        match ty {
            TypeShape::List(item, length) => {
                let count = self.create_local(COUNT);
                let body = match self.read_expression(item) {
                    Some(value) => {
                        vec![ts.create_expression_statement(ts.create_method_call(
                            ts.create_id(target),
                            PUSH,
                            vec![value],
                        ))]
                    }
                    None => {
                        let local = self.create_local(ITEM);
                        let mut body = self.read_value(item, &local);

                        body.push(ts.create_expression_statement(ts.create_method_call(
                            ts.create_id(target),
                            PUSH,
                            vec![ts.create_id(&local)],
                        )));

                        body
                    }
                };
                let mut statements = vec![ts.create_const(
                    target,
                    Some(self.types.map_type(ty)),
                    ts.create_array_literal(Vec::new()),
                )];
                let start = self.read_length(*length);

                statements.extend(self.create_item_loop(
                    Side::Reader,
                    self.requires(item),
                    body,
                    |body| ts.create_repeat(&count, start, body),
                ));

                statements
            }
            TypeShape::Record {
                key: key_shape,
                value: item,
                length,
            } => {
                let count = self.create_local(COUNT);
                let key = self.create_local(KEY);
                let local = self.create_local(ITEM);
                let validates = self.requires(key_shape) || self.requires(item);
                let is_object = matches!(**key_shape, TypeShape::String(..));
                let mut body = self.read_value(key_shape, &key);

                body.extend(self.read_value(item, &local));
                body.push(ts.create_expression_statement(if is_object {
                    ts.create_method_call(
                        ts.create_id(ts.import_runtime(self.codec.create_reader_symbol())),
                        SET_OBJECT_PROPERTY,
                        vec![
                            ts.create_id(target),
                            ts.create_id(&key),
                            ts.create_id(&local),
                        ],
                    )
                } else {
                    ts.create_method_call(
                        ts.create_id(target),
                        MAP_SET,
                        vec![ts.create_id(&key), ts.create_id(&local)],
                    )
                }));

                let mut statements = vec![if is_object {
                    ts.create_const(
                        target,
                        Some(self.types.map_type(ty)),
                        ts.create_object(Vec::new()),
                    )
                } else {
                    let map = ts.create_global_type(
                        MAP,
                        vec![self.types.map_type(key_shape), self.types.map_type(item)],
                    );

                    ts.create_const(
                        target,
                        Some(map),
                        ts.create_new(ts.create_global(MAP), Vec::new()),
                    )
                }];
                let start = self.read_length(*length);

                statements.extend(
                    self.create_item_loop(Side::Reader, validates, body, |body| {
                        ts.create_repeat(&count, start, body)
                    }),
                );

                statements
            }
            TypeShape::Nullable(inner) => {
                let local = self.create_local(VALUE);
                let mut present_statements = self.read_value(inner, &local);

                present_statements.push(ts.create_expression_statement(
                    ts.create_assignment(ts.create_id(target), ts.create_id(&local)),
                ));

                vec![
                    ts.create_let(target, self.types.map_type(ty), ts.create_null_literal()),
                    ts.create_if(
                        self.create_reader_call("readBool", Vec::new()),
                        present_statements,
                        None,
                    ),
                ]
            }
            _ => unreachable!("`read_expression` reads the other shapes"),
        }
    }
}
