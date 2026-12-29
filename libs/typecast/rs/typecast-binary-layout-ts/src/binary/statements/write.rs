use oxc_ast::ast::{BinaryOperator, Expression, Statement};
use typecast_binary_layout::{
    BlockPlan, FieldPlan, FieldValue, FieldsPlan, FlagWidth, IntEncoding, LengthEncoding,
    ListEncoding, Presence,
};
use typedef_schema::{Name, NumberKind, StringEncoding, TypeShape};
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

        // Pre-validate and check PackedInt fields before writing flag bytes.
        let mut packed_locals: Vec<(usize, String)> = Vec::new();

        for (idx, field) in block.fields.iter().enumerate() {
            if let FieldValue::PackedInt {
                kind, min, span, ..
            } = field.value
            {
                let access = Self::create_access(field, source);
                let val_expr = match self.requirements.create_bound_arguments(&field.ty) {
                    Some(mut bounds) => {
                        bounds.insert(0, ts.create_path(&access));

                        self.create_writer_call("validateRange", bounds)
                    }
                    None => ts.create_path(&access),
                };
                let diff = if min == 0 {
                    val_expr
                } else {
                    ts.create_binary(
                        val_expr,
                        BinaryOperator::Subtraction,
                        self.create_int_literal(kind, min),
                    )
                };
                let num_diff = if kind.is_64_bit_integer() {
                    ts.create_call(ts.create_global("Number"), vec![diff])
                } else {
                    diff
                };
                let local = self.create_local("packed");
                let make_throw = || {
                    vec![ts.create_throw(ts.create_new(
                        ts.create_global("RangeError"),
                        vec![ts.create_string_literal("value outside packed range")],
                    ))]
                };
                let field_stmts = vec![
                    ts.create_const(&local, None, num_diff),
                    ts.create_if(
                        ts.create_binary(
                            ts.create_id(&local),
                            BinaryOperator::LessThan,
                            ts.create_number_literal(0),
                        ),
                        make_throw(),
                        Some(vec![ts.create_if(
                            ts.create_binary(
                                ts.create_id(&local),
                                BinaryOperator::GreaterThan,
                                ts.create_number_literal(span),
                            ),
                            make_throw(),
                            None,
                        )]),
                    ),
                ];

                // Notice: declare `local` outside wrap_in_path? No, declare before or just validate inside:
                // Actually declare `const packed = ...` inside `wrap_in_path` would scope it to the same block (statements aren't in a `{}` block!).
                statements.extend(self.wrap_in_path(
                    Side::Writer,
                    &field.validation_path(),
                    &field.ty,
                    field_stmts,
                ));
                packed_locals.push((idx, local));
            }
        }

        for unit in 0..block.flags.len() {
            let terms: Vec<Expression<'a>> = block
                .fields
                .iter()
                .enumerate()
                .flat_map(|(idx, field)| {
                    let packed = packed_locals
                        .iter()
                        .find(|(i, _)| *i == idx)
                        .map(|(_, l)| l.as_str());

                    self.create_flag_terms(field, source, unit, packed)
                })
                .collect();

            let flags = terms
                .into_iter()
                .reduce(|left, right| ts.create_binary(left, BinaryOperator::BitwiseOR, right))
                .unwrap_or_else(|| ts.create_number_literal(0));

            statements.push(ts.create_expression_statement(
                self.create_writer_call(self.codec.flags_write_method(), vec![flags]),
            ));
        }

        if block.fixed_bytes > 0 && self.codec.flag_width() == FlagWidth::BYTE {
            let fixed = u32::try_from(block.fixed_bytes).expect("fixed_bytes fits in u32");

            statements.push(ts.create_expression_statement(
                self.create_writer_call("reserve", vec![ts.create_number_literal(fixed)]),
            ));
        }

        for fixed in &block.fixed_fields {
            statements.extend(self.write_field(&block.fields[fixed.index], source));
        }

        for &index in &block.tail_fields {
            statements.extend(self.write_field(&block.fields[index], source));
        }

        statements
    }

    fn create_flag_terms(
        &self,
        field: &FieldPlan<'_>,
        source: &str,
        unit: usize,
        packed_local: Option<&str>,
    ) -> Vec<Expression<'a>> {
        let ts = self.ts;
        let value = Self::create_access(field, source);

        if let Presence::OptionalNullableBool(bits) = field.presence {
            if bits.unit != unit {
                return Vec::new();
            }

            // 0=undefined, 1=null, 2=false, 3=true
            let code = ts.wrap_in_parentheses(ts.create_conditional(
                ts.create_binary(
                    ts.create_path(&value),
                    BinaryOperator::StrictEquality,
                    ts.create_undefined_literal(),
                ),
                ts.create_number_literal(0),
                ts.create_conditional(
                    ts.create_binary(
                        ts.create_path(&value),
                        BinaryOperator::StrictEquality,
                        ts.create_null_literal(),
                    ),
                    ts.create_number_literal(1),
                    ts.create_conditional(
                        ts.create_path(&value),
                        ts.create_number_literal(3),
                        ts.create_number_literal(2),
                    ),
                ),
            ));
            let expr = if bits.shift == 0 {
                code
            } else {
                ts.wrap_in_parentheses(ts.create_binary(
                    code,
                    BinaryOperator::ShiftLeft,
                    ts.create_number_literal(bits.shift),
                ))
            };

            return vec![expr];
        }

        if let FieldValue::PackedInt { bits, .. } = field.value {
            if bits.unit != unit {
                return Vec::new();
            }

            let local = packed_local.expect("packed local created above");
            let expr = if bits.shift == 0 {
                ts.create_id(local)
            } else {
                ts.wrap_in_parentheses(ts.create_binary(
                    ts.create_id(local),
                    BinaryOperator::ShiftLeft,
                    ts.create_number_literal(bits.shift),
                ))
            };

            return vec![expr];
        }

        let optional = field.presence.present_bit().is_some();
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
                .present_bit()
                .map(|bit| (bit, create_presence_check(BinaryOperator::StrictInequality))),
            field
                .presence
                .non_null_bit()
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
            FieldValue::Flag(_)
            | FieldValue::PackedOptionalNullableBool
            | FieldValue::PackedInt { .. } => return Vec::new(),
            FieldValue::Flatten { fields, .. } => {
                let field_statements = self.write_fields(fields, source);

                return self.wrap_in_path(
                    Side::Writer,
                    &field.validation_path(),
                    &field.ty,
                    field_statements,
                );
            }
            FieldValue::Value(ty) => ty,
        };
        let value = Self::create_access(field, source);
        let condition = match (field.presence.present_bit(), field.presence.non_null_bit()) {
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

        self.wrap_in_path(
            Side::Writer,
            &field.validation_path(),
            &field.ty,
            write_statements,
        )
    }

    fn create_access(field: &FieldPlan<'_>, source: &str) -> String {
        format!("{source}.{}", field.field.name.to_property_name())
    }

    fn write_number_value(
        &self,
        kind: NumberKind,
        bounds: &typedef_schema::Range,
        ty: &TypeShape<'_>,
        value: &str,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let checked_expr = match self.requirements.create_bound_arguments(ty) {
            Some(mut b) => {
                b.insert(0, ts.create_path(value));

                self.create_writer_call("validateRange", b)
            }
            None => ts.create_path(value),
        };
        let encoding = self.resolve_int(kind, bounds);
        let is_big = kind.is_64_bit_integer();

        match encoding {
            IntEncoding::Constant(expected) => {
                let lit = self.create_int_literal(kind, expected);

                vec![ts.create_if(
                    ts.create_binary(checked_expr, BinaryOperator::StrictInequality, lit),
                    vec![ts.create_throw(ts.create_new(
                        ts.create_global("RangeError"),
                        vec![ts.create_string_literal("value does not match constant range")],
                    ))],
                    None,
                )]
            }
            IntEncoding::FixedU8 { min } if !(kind == NumberKind::U8 && min == 0) => {
                let diff = if min == 0 {
                    checked_expr
                } else {
                    ts.create_binary(
                        checked_expr,
                        BinaryOperator::Subtraction,
                        self.create_int_literal(kind, min),
                    )
                };
                let arg = if is_big {
                    ts.create_call(ts.create_global("Number"), vec![diff])
                } else {
                    diff
                };

                vec![ts.create_expression_statement(self.create_writer_call("writeU8", vec![arg]))]
            }
            IntEncoding::FixedU16 { min } => {
                let diff = if min == 0 {
                    checked_expr
                } else {
                    ts.create_binary(
                        checked_expr,
                        BinaryOperator::Subtraction,
                        self.create_int_literal(kind, min),
                    )
                };
                let arg = if is_big {
                    ts.create_call(ts.create_global("Number"), vec![diff])
                } else {
                    diff
                };

                vec![ts.create_expression_statement(
                    self.create_writer_call("writeFixed16", vec![arg]),
                )]
            }
            IntEncoding::UnsignedVarint { min }
                if !(matches!(kind, NumberKind::U16 | NumberKind::U32 | NumberKind::U64)
                    && min == 0) =>
            {
                let diff = if min == 0 {
                    checked_expr
                } else {
                    ts.create_binary(
                        checked_expr,
                        BinaryOperator::Subtraction,
                        self.create_int_literal(kind, min),
                    )
                };
                let method = if is_big {
                    "writeVaruint64"
                } else {
                    "writeVaruint"
                };

                vec![ts.create_expression_statement(self.create_writer_call(method, vec![diff]))]
            }
            IntEncoding::NegatedVarint { max } => {
                let diff = ts.create_binary(
                    self.create_int_literal(kind, max),
                    BinaryOperator::Subtraction,
                    checked_expr,
                );
                let method = if is_big {
                    "writeVaruint64"
                } else {
                    "writeVaruint"
                };

                vec![ts.create_expression_statement(self.create_writer_call(method, vec![diff]))]
            }
            _ => vec![ts.create_expression_statement(self.create_writer_call(
                &format!("write{}", Name::from_snake(kind.keyword()).to_pascal()),
                vec![checked_expr],
            ))],
        }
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
            TypeShape::String(StringEncoding::Utf8, requirements) => {
                let len_enc = self.resolve_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    let method = if requirements.is_any() {
                        "writeString"
                    } else {
                        "writeValidatedString"
                    };
                    let mut arguments = vec![ts.create_path(value)];

                    if !requirements.is_any() {
                        arguments.extend(self.requirements.create_string_arguments(requirements));
                    }

                    return vec![
                        ts.create_expression_statement(self.create_writer_call(method, arguments)),
                    ];
                }

                let bytes_local = self.create_local("bytes");
                let mut stmts = vec![ts.create_const(
                    &bytes_local,
                    None,
                    self.create_writer_call("encodeUtf8Temp", vec![ts.create_path(value)]),
                )];

                stmts.extend(self.create_length_write_statements(
                    len_enc,
                    ts.create_member(ts.create_id(&bytes_local), LENGTH),
                    requirements.length,
                ));
                if requirements.is_any() {
                    stmts.push(ts.create_expression_statement(
                        self.create_writer_call("writeRaw", vec![ts.create_id(&bytes_local)]),
                    ));
                } else {
                    let mut args = vec![ts.create_id(&bytes_local)];

                    args.extend(self.requirements.create_string_arguments(requirements));
                    stmts.push(ts.create_expression_statement(
                        self.create_writer_call("writeValidatedUtf8Bytes", args),
                    ));
                }

                stmts
            }
            TypeShape::String(StringEncoding::Utf16Le, requirements) => {
                let len_enc = self.resolve_utf16_le_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    let method = if requirements.is_any() {
                        "writeUtf16Le"
                    } else {
                        "writeValidatedUtf16Le"
                    };
                    let mut arguments = vec![ts.create_path(value)];

                    if !requirements.is_any() {
                        arguments.extend(self.requirements.create_string_arguments(requirements));
                    }

                    return vec![
                        ts.create_expression_statement(self.create_writer_call(method, arguments)),
                    ];
                }

                let mut stmts = self.create_length_write_statements(
                    len_enc,
                    ts.create_member(ts.create_path(value), LENGTH),
                    typedef_schema::Length::ANY,
                );

                if requirements.is_any() {
                    stmts.push(ts.create_expression_statement(
                        self.create_writer_call("writeUtf16LeBody", vec![ts.create_path(value)]),
                    ));
                } else {
                    let mut args = vec![ts.create_path(value)];

                    args.extend(self.requirements.create_string_arguments(requirements));
                    stmts.push(ts.create_expression_statement(
                        self.create_writer_call("writeValidatedUtf16LeBody", args),
                    ));
                }

                stmts
            }
            TypeShape::Bytes(length) => {
                let len_enc = self.resolve_length(*length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if !length.is_any() {
                        let mut arguments = vec![ts.create_path(value)];

                        arguments.extend(self.requirements.create_length_arguments(*length));

                        return vec![ts.create_expression_statement(
                            self.create_writer_call("writeValidatedBytes", arguments),
                        )];
                    }

                    return vec![ts.create_expression_statement(
                        self.create_writer_call("writeBytes", vec![ts.create_path(value)]),
                    )];
                }

                let bytes_local = self.create_local("bytes");
                let mut stmts = vec![ts.create_const(&bytes_local, None, ts.create_path(value))];

                stmts.extend(self.create_length_write_statements(
                    len_enc,
                    ts.create_member(ts.create_id(&bytes_local), LENGTH),
                    *length,
                ));
                stmts.push(ts.create_expression_statement(
                    self.create_writer_call("writeRaw", vec![ts.create_id(&bytes_local)]),
                ));

                stmts
            }
            TypeShape::Number(kind, bounds) => self.write_number_value(*kind, bounds, ty, value),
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
                let mut statements = vec![ts.create_const(&items, None, ts.create_path(value))];

                statements.extend(self.create_length_write_statements(
                    self.resolve_length(*length),
                    ts.create_member(ts.create_id(&items), LENGTH),
                    *length,
                ));

                match ListEncoding::resolve(item) {
                    ListEncoding::PackedBool => {
                        statements.push(ts.create_expression_statement(
                            self.create_writer_call("writeBoolList", vec![ts.create_id(&items)]),
                        ));
                    }
                    ListEncoding::PackedNullableBool => {
                        statements.push(ts.create_expression_statement(self.create_writer_call(
                            "writeNullableBoolList",
                            vec![ts.create_id(&items)],
                        )));
                    }
                    ListEncoding::PresenceBitset => {
                        let TypeShape::Nullable(inner) = item.as_ref() else {
                            unreachable!("PresenceBitset is always Nullable");
                        };
                        let local = self.create_local(ITEM);

                        statements.push(ts.create_expression_statement(
                            self.create_writer_call(
                                "writePresenceBits",
                                vec![ts.create_id(&items)],
                            ),
                        ));

                        let inner_write = self.write_value(inner, &local);
                        let body = vec![ts.create_if(
                            ts.create_binary(
                                ts.create_id(&local),
                                BinaryOperator::StrictInequality,
                                ts.create_null_literal(),
                            ),
                            inner_write,
                            None,
                        )];

                        statements.extend(self.create_item_loop(
                            Side::Writer,
                            self.requires(item),
                            body,
                            |body| ts.create_for_of(&local, ts.create_id(&items), body),
                        ));
                    }
                    ListEncoding::Items => {
                        if !self.requires(item)
                            && let Some(bulk) = Self::bulk_list_write_method(item)
                        {
                            statements.push(ts.create_expression_statement(
                                self.create_writer_call(bulk, vec![ts.create_id(&items)]),
                            ));
                        } else {
                            let local = self.create_local(ITEM);
                            let body = self.write_value(item, &local);

                            statements.extend(self.create_item_loop(
                                Side::Writer,
                                self.requires(item),
                                body,
                                |body| ts.create_for_of(&local, ts.create_id(&items), body),
                            ));
                        }
                    }
                }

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
                let len_enc = self.resolve_length(*length);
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

                    let mut statements = vec![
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
                    ];

                    statements.extend(self.create_length_write_statements(
                        len_enc,
                        ts.create_member(ts.create_id(&keys), LENGTH),
                        *length,
                    ));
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

                let mut statements = vec![ts.create_const(&record, None, ts.create_path(value))];

                statements.extend(self.create_length_write_statements(
                    len_enc,
                    ts.create_member(ts.create_id(&record), SIZE),
                    *length,
                ));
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

    fn bulk_list_write_method(item: &TypeShape<'_>) -> Option<&'static str> {
        match item {
            TypeShape::Number(NumberKind::U8, bounds) if bounds.is_any() => Some("writeU8List"),
            TypeShape::Number(NumberKind::I8, bounds) if bounds.is_any() => Some("writeI8List"),
            TypeShape::Number(NumberKind::F32, bounds) if bounds.is_any() => Some("writeF32List"),
            TypeShape::Number(NumberKind::F64, bounds) if bounds.is_any() => Some("writeF64List"),
            TypeShape::Number(NumberKind::Fixed32, bounds) if bounds.is_any() => {
                Some("writeFixed32List")
            }
            TypeShape::Number(NumberKind::Fixed64, bounds) if bounds.is_any() => {
                Some("writeFixed64List")
            }
            _ => None,
        }
    }
}
