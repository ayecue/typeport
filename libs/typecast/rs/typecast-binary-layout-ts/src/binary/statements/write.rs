use oxc_ast::ast::{BinaryOperator, Expression, Statement};
use typecast_binary_layout::{BlockPlan, FieldPlan, FieldValue, FieldsPlan};
use typedef_schema::{Length, Name, StringEncoding, TypeShape};
use typedef_ts::TsName;

use super::{ABSENT, BinaryStatementBuilder, PRESENT, Side};

const ITEMS: &str = "items";
const ITEM: &str = "item";
const RECORD: &str = "record";
const KEYS: &str = "keys";
const KEY: &str = "key";
const VALUE: &str = "value";
const LENGTH: &str = "length";
const OBJECT: &str = "Object";
const OBJECT_KEYS: &str = "keys";
const MAP_KEYS: &str = "keys";
const MAP_GET: &str = "get";
const SIZE: &str = "size";
const WRITE: &str = "write";

impl<'a> BinaryStatementBuilder<'_, 'a> {
    pub fn write_fields(&self, plan: &FieldsPlan<'_>, source: &str) -> Vec<Statement<'a>> {
        let mut statements = Vec::new();

        for block in &plan.blocks {
            let block_statements = self.write_block(block, source);

            match block.since {
                0 => statements.extend(block_statements),
                minor => statements.push(self.ts.create_if(
                    self.create_writer_minor_check(minor),
                    block_statements,
                    None,
                )),
            }
        }

        statements
    }

    fn write_block(&self, block: &BlockPlan<'_>, source: &str) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let mut statements = Vec::new();

        for unit in 0..block.flags.len() {
            let flags = block
                .fields
                .iter()
                .flat_map(|field| self.create_flag_terms(field, source, unit))
                .reduce(|left, right| ts.create_binary(left, BinaryOperator::BitwiseOR, right))
                .unwrap_or_else(|| ts.create_number_literal(0));

            statements.push(ts.create_expression_statement(
                self.create_writer_call(self.codec.flags_write_method(), vec![flags]),
            ));
        }

        for field in &block.fields {
            statements.extend(self.write_field(field, source));
        }

        statements
    }

    fn create_flag_terms(
        &self,
        field: &FieldPlan<'_>,
        source: &str,
        unit: usize,
    ) -> Vec<Expression<'a>> {
        let ts = self.ts;
        let value = Self::create_access(field, source);
        let optional = field.presence.present.is_some();
        let create_presence_check = |operator| {
            ts.create_binary(
                ts.create_path(&value),
                operator,
                ts.create_undefined_literal(),
            )
        };
        let create_non_null_check = || {
            if optional {
                ts.create_binary(
                    ts.create_path(&value),
                    BinaryOperator::Inequality,
                    ts.create_null_literal(),
                )
            } else {
                ts.create_binary(
                    ts.create_path(&value),
                    BinaryOperator::StrictInequality,
                    ts.create_null_literal(),
                )
            }
        };
        let create_flag_expression = || {
            if field.presence.is_required() {
                ts.create_path(&value)
            } else {
                ts.create_binary(
                    ts.create_path(&value),
                    BinaryOperator::StrictEquality,
                    ts.create_boolean_literal(true),
                )
            }
        };
        let bits = [
            field
                .presence
                .present
                .map(|bit| (bit, create_presence_check(BinaryOperator::StrictInequality))),
            field
                .presence
                .non_null
                .map(|bit| (bit, create_non_null_check())),
            Self::find_flag(field).map(|bit| (bit, create_flag_expression())),
        ];

        bits.into_iter()
            .flatten()
            .filter(|(bit, _)| bit.unit == unit)
            .map(|(bit, condition)| {
                ts.wrap_in_parentheses(ts.create_conditional(
                    condition,
                    ts.create_number_literal(bit.mask),
                    ts.create_number_literal(0),
                ))
            })
            .collect()
    }

    fn write_field(&self, field: &FieldPlan<'_>, source: &str) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let ty = match &field.value {
            FieldValue::Flag(_) => return Vec::new(),
            FieldValue::Flatten { fields, .. } => {
                let field_statements = self.write_fields(fields, source);

                return self.wrap_in_field(
                    Side::Writer,
                    field.position,
                    &field.ty,
                    field_statements,
                );
            }
            FieldValue::Value(ty) => ty,
        };
        let value = Self::create_access(field, source);
        let condition = match (field.presence.present, field.presence.non_null) {
            (None, None) => None,
            (Some(_), None) => Some((
                BinaryOperator::StrictInequality,
                ts.create_undefined_literal(),
            )),
            (None, Some(_)) => Some((BinaryOperator::StrictInequality, ts.create_null_literal())),
            (Some(_), Some(_)) => Some((BinaryOperator::Inequality, ts.create_null_literal())),
        };
        let write_statements =
            self.wrap_at_import_minor(Side::Writer, &field.field.ty, self.write_value(ty, &value));
        let write_statements = match condition {
            None => write_statements,
            Some((operator, absent_literal)) => {
                vec![ts.create_if(
                    ts.create_binary(ts.create_path(&value), operator, absent_literal),
                    write_statements,
                    None,
                )]
            }
        };

        self.wrap_in_field(Side::Writer, field.position, &field.ty, write_statements)
    }

    fn create_access(field: &FieldPlan<'_>, source: &str) -> String {
        format!("{source}.{}", field.field.name.to_property_name())
    }

    fn write_length(&self, length: Expression<'a>, requirement: Length) -> Expression<'a> {
        if requirement.is_any() {
            return self.create_writer_call("writeLength", vec![length]);
        }

        let mut arguments = vec![length];

        arguments.extend(self.requirements.create_length_arguments(requirement));

        self.create_writer_call("writeValidatedLength", arguments)
    }

    pub fn write_value(&self, ty: &TypeShape<'_>, value: &str) -> Vec<Statement<'a>> {
        let ts = self.ts;

        match ty {
            TypeShape::Bool => {
                vec![ts.create_expression_statement(
                    self.create_writer_call("writeBool", vec![ts.create_path(value)]),
                )]
            }
            TypeShape::Char => vec![ts.create_expression_statement(
                self.create_writer_call("writeChar", vec![ts.create_path(value)]),
            )],
            TypeShape::String(encoding, requirements) => {
                let method = match (encoding, requirements.is_any()) {
                    (StringEncoding::Utf8, true) => "writeString",
                    (StringEncoding::Utf8, false) => "writeValidatedString",
                    (StringEncoding::Utf16Le, true) => "writeUtf16Le",
                    (StringEncoding::Utf16Le, false) => "writeValidatedUtf16Le",
                };
                let mut arguments = vec![ts.create_path(value)];

                if !requirements.is_any() {
                    arguments.extend(self.requirements.create_string_arguments(requirements));
                }

                vec![ts.create_expression_statement(self.create_writer_call(method, arguments))]
            }
            TypeShape::Bytes(length) if !length.is_any() => {
                let mut arguments = vec![ts.create_path(value)];

                arguments.extend(self.requirements.create_length_arguments(*length));

                vec![ts.create_expression_statement(
                    self.create_writer_call("writeValidatedBytes", arguments),
                )]
            }
            TypeShape::Bytes(_) => vec![ts.create_expression_statement(
                self.create_writer_call("writeBytes", vec![ts.create_path(value)]),
            )],
            TypeShape::Number(kind, _) => {
                let value = match self.requirements.create_bound_arguments(ty) {
                    Some(mut bounds) => {
                        bounds.insert(0, ts.create_path(value));

                        self.create_writer_call("validateRange", bounds)
                    }
                    None => ts.create_path(value),
                };

                vec![ts.create_expression_statement(self.create_writer_call(
                    &format!("write{}", Name::from_snake(kind.keyword()).to_pascal()),
                    vec![value],
                ))]
            }
            TypeShape::Struct(_) | TypeShape::Union(_) if !self.standalone => {
                vec![ts.create_expression_statement(ts.create_method_call(
                    ts.create_path(value),
                    WRITE,
                    vec![ts.create_id(super::WRITER)],
                ))]
            }
            TypeShape::Enumeration(name) | TypeShape::Struct(name) | TypeShape::Union(name) => {
                vec![ts.create_expression_statement(ts.create_method_call(
                    ts.create_path(&self.codec_name(name)),
                    WRITE,
                    vec![ts.create_id(super::WRITER), ts.create_path(value)],
                ))]
            }
            TypeShape::Nullable(inner) => {
                let local = self.create_local(VALUE);
                let mut present_statements =
                    vec![ts.create_expression_statement(self.create_writer_call(
                        self.codec.presence_write_method(),
                        vec![ts.create_number_literal(PRESENT)],
                    ))];

                present_statements.extend(self.write_value(inner, &local));

                vec![
                    ts.create_const(&local, None, ts.create_path(value)),
                    ts.create_if(
                        ts.create_binary(
                            ts.create_id(&local),
                            BinaryOperator::StrictEquality,
                            ts.create_null_literal(),
                        ),
                        vec![ts.create_expression_statement(self.create_writer_call(
                            self.codec.presence_write_method(),
                            vec![ts.create_number_literal(ABSENT)],
                        ))],
                        Some(present_statements),
                    ),
                ]
            }
            TypeShape::List(item, length) => {
                let items = self.create_local(ITEMS);
                let local = self.create_local(ITEM);
                let mut statements = vec![
                    ts.create_const(&items, None, ts.create_path(value)),
                    ts.create_expression_statement(
                        self.write_length(ts.create_member(ts.create_id(&items), LENGTH), *length),
                    ),
                ];
                let body = self.write_value(item, &local);

                statements.extend(self.create_item_loop(
                    Side::Writer,
                    self.requires(item),
                    body,
                    |body| ts.create_for_of(&local, ts.create_id(&items), body),
                ));

                statements
            }
            TypeShape::Record {
                key: key_shape,
                value: item,
                length,
            } => {
                let record = self.create_local(RECORD);
                let keys =
                    matches!(**key_shape, TypeShape::String(..)).then(|| self.create_local(KEYS));
                let key = self.create_local(KEY);
                let local = self.create_local(ITEM);
                let validates = self.requires(key_shape) || self.requires(item);
                let mut body = self.write_value(key_shape, &key);

                if let Some(keys) = keys {
                    body.push(ts.create_const(
                        &local,
                        None,
                        ts.create_non_null(
                            ts.create_index(ts.create_id(&record), ts.create_id(&key)),
                        ),
                    ));
                    body.extend(self.write_value(item, &local));

                    let mut statements =
                        vec![
                            ts.create_const(&record, None, ts.create_path(value)),
                            ts.create_const(
                                &keys,
                                None,
                                ts.create_method_call(
                                    ts.create_global(OBJECT),
                                    OBJECT_KEYS,
                                    vec![ts.create_id(&record)],
                                ),
                            ),
                            ts.create_expression_statement(self.write_length(
                                ts.create_member(ts.create_id(&keys), LENGTH),
                                *length,
                            )),
                        ];

                    statements.extend(self.create_item_loop(
                        Side::Writer,
                        validates,
                        body,
                        |body| ts.create_for_of(&key, ts.create_id(&keys), body),
                    ));

                    return statements;
                }

                body.push(ts.create_const(
                    &local,
                    None,
                    ts.create_non_null(ts.create_method_call(
                        ts.create_id(&record),
                        MAP_GET,
                        vec![ts.create_id(&key)],
                    )),
                ));
                body.extend(self.write_value(item, &local));

                let mut statements = vec![
                    ts.create_const(&record, None, ts.create_path(value)),
                    ts.create_expression_statement(
                        self.write_length(ts.create_member(ts.create_id(&record), SIZE), *length),
                    ),
                ];

                statements.extend(
                    self.create_item_loop(Side::Writer, validates, body, |body| {
                        ts.create_for_of(
                            &key,
                            ts.create_method_call(ts.create_id(&record), MAP_KEYS, Vec::new()),
                            body,
                        )
                    }),
                );

                statements
            }
        }
    }
}
