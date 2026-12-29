use oxc_ast::ast::{BinaryOperator, Expression, Statement};
use typecast_binary_layout::{
    Bit, BlockPlan, FieldPlan, FieldValue, FieldsPlan, FlagWidth, IntEncoding, LengthEncoding,
    ListEncoding, Presence,
};
use typedef_schema::{FillSource, Name, NumberKind, StringEncoding, TypeShape};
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
        let mut bindings = Vec::new();

        // 1. Header-only fields (Flag, PackedOptionalNullableBool, PackedInt).
        for field in &block.fields {
            if matches!(
                field.value,
                FieldValue::Flag(_)
                    | FieldValue::PackedOptionalNullableBool
                    | FieldValue::PackedInt { .. }
            ) {
                let local = field.field.name.to_local_name();
                let read_statements = self.read_field(field, &flags, &local);

                statements.extend(self.wrap_in_path(
                    Side::Reader,
                    &field.validation_path(),
                    &field.ty,
                    read_statements,
                ));
                bindings.push(FieldBinding {
                    property: field.field.name.to_property_name(),
                    local,
                });
            }
        }

        // 2. Fixed-prefix fields (single ensureUnread check).
        if block.fixed_bytes > 0 && self.codec.flag_width() == FlagWidth::BYTE {
            let fixed = u32::try_from(block.fixed_bytes).expect("fixed_bytes fits in u32");

            statements.push(self.ts.create_expression_statement(
                self.create_reader_call("ensureUnread", vec![self.ts.create_number_literal(fixed)]),
            ));
        }

        for fixed in &block.fixed_fields {
            let field = &block.fields[fixed.index];
            let local = field.field.name.to_local_name();
            let read_statements = self.read_field(field, &flags, &local);

            statements.extend(self.wrap_in_path(
                Side::Reader,
                &field.validation_path(),
                &field.ty,
                read_statements,
            ));
            bindings.push(FieldBinding {
                property: field.field.name.to_property_name(),
                local,
            });
        }

        // 3. Variable/optional tail fields.
        for &index in &block.tail_fields {
            let field = &block.fields[index];

            if let FieldValue::Flatten {
                fields: inner_plan, ..
            } = &field.value
            {
                let (read_statements, inner_fields) = self.read_fields(inner_plan);

                statements.extend(self.wrap_in_path(
                    Side::Reader,
                    &field.validation_path(),
                    &field.ty,
                    read_statements,
                ));
                bindings.extend(inner_fields);
                continue;
            }

            let local = field.field.name.to_local_name();
            let read_statements = self.read_field(field, &flags, &local);

            statements.extend(self.wrap_in_path(
                Side::Reader,
                &field.validation_path(),
                &field.ty,
                read_statements,
            ));
            bindings.push(FieldBinding {
                property: field.field.name.to_property_name(),
                local,
            });
        }

        (statements, bindings)
    }

    fn read_block_into(&self, block: &BlockPlan<'_>) -> (Vec<Statement<'a>>, Vec<FieldBinding>) {
        let ts = self.ts;
        let mut statements = Vec::new();
        let flags = self.read_flags(block, &mut statements);
        let mut fields = Vec::new();

        let emit_field = |statements: &mut Vec<Statement<'a>>,
                          fields: &mut Vec<FieldBinding>,
                          field: &FieldPlan<'_>| {
            let local = field.field.name.to_local_name();
            let value_local = self.create_local(VALUE);
            let read_statements = self.read_field(field, &flags, &value_local);

            statements.extend(self.wrap_in_path(
                Side::Reader,
                &field.validation_path(),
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
        };

        for field in &block.fields {
            if matches!(
                field.value,
                FieldValue::Flag(_)
                    | FieldValue::PackedOptionalNullableBool
                    | FieldValue::PackedInt { .. }
            ) {
                emit_field(&mut statements, &mut fields, field);
            }
        }

        if block.fixed_bytes > 0 && self.codec.flag_width() == FlagWidth::BYTE {
            let fixed = u32::try_from(block.fixed_bytes).expect("fixed_bytes fits in u32");

            statements.push(ts.create_expression_statement(
                self.create_reader_call("ensureUnread", vec![ts.create_number_literal(fixed)]),
            ));
        }

        for fixed in &block.fixed_fields {
            emit_field(&mut statements, &mut fields, &block.fields[fixed.index]);
        }

        for &index in &block.tail_fields {
            emit_field(&mut statements, &mut fields, &block.fields[index]);
        }

        (statements, fields)
    }

    fn read_flags(
        &self,
        block: &BlockPlan<'_>,
        statements: &mut Vec<Statement<'a>>,
    ) -> Vec<String> {
        let ts = self.ts;
        let is_byte = self.codec.flag_width() == FlagWidth::BYTE;

        block
            .flags
            .iter()
            .enumerate()
            .map(|(unit, mask)| {
                let local = self.create_local(FLAGS);
                let pair = block.canonical_pairs[unit];
                let call = if is_byte && pair != 0 {
                    self.create_reader_call(
                        "readFlagsChecked",
                        vec![
                            ts.create_number_literal(*mask),
                            ts.create_number_literal(pair),
                        ],
                    )
                } else {
                    self.create_reader_call("readFlags", vec![ts.create_number_literal(*mask)])
                };

                statements.push(ts.create_const(&local, None, call));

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
            FieldValue::Flag(_)
            | FieldValue::PackedOptionalNullableBool
            | FieldValue::PackedInt { .. }
            | FieldValue::Flatten { .. } => statements,
        }
    }

    fn read_field_value(
        &self,
        field: &FieldPlan<'_>,
        flags: &[String],
        local: &str,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;

        if let Presence::OptionalNullableBool(bits) = field.presence {
            let code_local = self.create_local("code");
            let shifted = if bits.shift == 0 {
                ts.create_id(&flags[bits.unit])
            } else {
                ts.wrap_in_parentheses(ts.create_binary(
                    ts.create_id(&flags[bits.unit]),
                    BinaryOperator::ShiftRightZeroFill,
                    ts.create_number_literal(bits.shift),
                ))
            };
            let code_expr = ts.create_binary(
                shifted,
                BinaryOperator::BitwiseAnd,
                ts.create_number_literal(3),
            );
            let val_expr = ts.create_conditional(
                ts.create_binary(
                    ts.create_id(&code_local),
                    BinaryOperator::StrictEquality,
                    ts.create_number_literal(0),
                ),
                ts.create_undefined_literal(),
                ts.create_conditional(
                    ts.create_binary(
                        ts.create_id(&code_local),
                        BinaryOperator::StrictEquality,
                        ts.create_number_literal(1),
                    ),
                    ts.create_null_literal(),
                    ts.create_binary(
                        ts.create_id(&code_local),
                        BinaryOperator::StrictEquality,
                        ts.create_number_literal(3),
                    ),
                ),
            );

            return vec![
                ts.create_const(&code_local, None, code_expr),
                ts.create_const(local, None, val_expr),
            ];
        }

        if let FieldValue::PackedInt {
            kind, bits, min, ..
        } = field.value
        {
            let shifted = if bits.shift == 0 {
                ts.create_id(&flags[bits.unit])
            } else {
                ts.wrap_in_parentheses(ts.create_binary(
                    ts.create_id(&flags[bits.unit]),
                    BinaryOperator::ShiftRightZeroFill,
                    ts.create_number_literal(bits.shift),
                ))
            };
            let raw = ts.wrap_in_parentheses(ts.create_binary(
                shifted,
                BinaryOperator::BitwiseAnd,
                ts.create_number_literal(bits.value_mask()),
            ));
            let base = if kind.is_64_bit_integer() {
                ts.create_call(ts.create_global("BigInt"), vec![raw])
            } else {
                raw
            };
            let val = if min == 0 {
                base
            } else {
                ts.create_binary(
                    base,
                    BinaryOperator::Addition,
                    self.create_int_literal(kind, min),
                )
            };
            let validated = match self.requirements.create_bound_arguments(&field.ty) {
                Some(mut bounds) => {
                    bounds.insert(0, val);

                    self.create_reader_call("validateRange", bounds)
                }
                None => val,
            };

            return vec![ts.create_const(local, None, validated)];
        }

        let (value, ty) = match &field.value {
            FieldValue::Flag(bit) => (Some(self.create_flag_check(flags, *bit)), None),
            FieldValue::Value(ty) => (self.read_expression(ty), Some(ty)),
            FieldValue::PackedOptionalNullableBool
            | FieldValue::PackedInt { .. }
            | FieldValue::Flatten { .. } => unreachable!("handled above"),
        };
        let Some(value) = value else {
            return ty.map_or_else(Vec::new, |ty| {
                self.read_field_statements(field, ty, flags, local)
            });
        };
        let value = match field.presence.non_null_bit() {
            Some(bit) => ts.create_conditional(
                self.create_flag_check(flags, bit),
                value,
                ts.create_null_literal(),
            ),
            None => value,
        };
        let value = match field.presence.present_bit() {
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

        if field.presence.non_null_bit().is_some() {
            type_list.push(ts.create_null_type());
            initial_value = ts.create_null_literal();
        }

        if field.presence.present_bit().is_some() {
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
                    let else_statements = field.presence.present_bit().is_some().then(|| {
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
        let non_null_statements = read(field.presence.non_null_bit());
        let mut statements =
            vec![ts.create_let(local, ts.create_union_type(type_list), initial_value)];

        match field.presence.present_bit() {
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

    fn read_number_expression(
        &self,
        kind: NumberKind,
        bounds: &typedef_schema::Range,
        ty: &TypeShape<'_>,
    ) -> Expression<'a> {
        let ts = self.ts;
        let encoding = self.resolve_int(kind, bounds);
        let is_big = kind.is_64_bit_integer();

        let value = match encoding {
            IntEncoding::Constant(val) => return self.create_int_literal(kind, val),
            IntEncoding::FixedU8 { min } if !(kind == NumberKind::U8 && min == 0) => {
                let raw = self.create_reader_call("readU8", Vec::new());
                let base = if is_big {
                    ts.create_call(ts.create_global("BigInt"), vec![raw])
                } else {
                    raw
                };

                if min == 0 {
                    base
                } else {
                    ts.create_binary(
                        base,
                        BinaryOperator::Addition,
                        self.create_int_literal(kind, min),
                    )
                }
            }
            IntEncoding::FixedU16 { min } => {
                let raw = self.create_reader_call("readFixed16", Vec::new());
                let base = if is_big {
                    ts.create_call(ts.create_global("BigInt"), vec![raw])
                } else {
                    raw
                };

                if min == 0 {
                    base
                } else {
                    ts.create_binary(
                        base,
                        BinaryOperator::Addition,
                        self.create_int_literal(kind, min),
                    )
                }
            }
            IntEncoding::UnsignedVarint { min }
                if !(matches!(kind, NumberKind::U16 | NumberKind::U32 | NumberKind::U64)
                    && min == 0) =>
            {
                let raw = self.create_reader_call(
                    if is_big {
                        "readVaruint64"
                    } else {
                        "readVaruint"
                    },
                    Vec::new(),
                );

                if min == 0 {
                    raw
                } else {
                    ts.create_binary(
                        raw,
                        BinaryOperator::Addition,
                        self.create_int_literal(kind, min),
                    )
                }
            }
            IntEncoding::NegatedVarint { max } => {
                let raw = self.create_reader_call(
                    if is_big {
                        "readVaruint64"
                    } else {
                        "readVaruint"
                    },
                    Vec::new(),
                );

                ts.create_binary(
                    self.create_int_literal(kind, max),
                    BinaryOperator::Subtraction,
                    raw,
                )
            }
            _ => self.create_reader_call(
                &format!("read{}", Name::from_snake(kind.keyword()).to_pascal()),
                Vec::new(),
            ),
        };

        match self.requirements.create_bound_arguments(ty) {
            Some(mut bounds) => {
                bounds.insert(0, value);

                self.create_reader_call("validateRange", bounds)
            }
            None => value,
        }
    }

    pub fn read_expression(&self, ty: &TypeShape<'_>) -> Option<Expression<'a>> {
        let ts = self.ts;

        Some(match ty {
            TypeShape::Bool => self.create_reader_call("readBool", Vec::new()),
            TypeShape::Char => self.create_reader_call("readChar", Vec::new()),
            TypeShape::String(StringEncoding::Utf8, requirements) => {
                let len_enc = self.resolve_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    let method = if requirements.is_any() {
                        "readString"
                    } else {
                        "readValidatedString"
                    };
                    let arguments = if requirements.is_any() {
                        Vec::new()
                    } else {
                        self.requirements.create_string_arguments(requirements)
                    };

                    self.create_reader_call(method, arguments)
                } else {
                    let len_expr =
                        self.create_length_read_expr(len_enc, typedef_schema::Length::ANY);

                    if requirements.is_any() {
                        self.create_reader_call("readStringWithLength", vec![len_expr])
                    } else {
                        let mut args = vec![len_expr];

                        args.extend(self.requirements.create_string_arguments(requirements));

                        self.create_reader_call("readValidatedStringWithLength", args)
                    }
                }
            }
            TypeShape::String(StringEncoding::Utf16Le, requirements) => {
                let len_enc = self.resolve_utf16_le_length(requirements.length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    let method = if requirements.is_any() {
                        "readUtf16Le"
                    } else {
                        "readValidatedUtf16Le"
                    };
                    let arguments = if requirements.is_any() {
                        Vec::new()
                    } else {
                        self.requirements.create_string_arguments(requirements)
                    };

                    self.create_reader_call(method, arguments)
                } else {
                    let units_expr =
                        self.create_length_read_expr(len_enc, typedef_schema::Length::ANY);

                    if requirements.is_any() {
                        self.create_reader_call("readUtf16LeWithUnits", vec![units_expr])
                    } else {
                        let mut args = vec![units_expr];

                        args.extend(self.requirements.create_string_arguments(requirements));

                        self.create_reader_call("readValidatedUtf16LeWithUnits", args)
                    }
                }
            }
            TypeShape::Bytes(length) => {
                let len_enc = self.resolve_length(*length);

                if matches!(len_enc, LengthEncoding::Varuint) {
                    if length.is_any() {
                        self.create_reader_call("readBytes", Vec::new())
                    } else {
                        self.create_reader_call(
                            "readValidatedBytes",
                            self.requirements.create_length_arguments(*length),
                        )
                    }
                } else {
                    let len_expr =
                        self.create_length_read_expr(len_enc, typedef_schema::Length::ANY);

                    if length.is_any() || matches!(len_enc, LengthEncoding::Exact(_)) {
                        self.create_reader_call("readBytesWithLength", vec![len_expr])
                    } else {
                        let mut args = vec![len_expr];

                        args.extend(self.requirements.create_length_arguments(*length));

                        self.create_reader_call("readValidatedBytesWithLength", args)
                    }
                }
            }
            TypeShape::Number(kind, bounds) => self.read_number_expression(*kind, bounds, ty),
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

    pub fn read_value(&self, ty: &TypeShape<'_>, target: &str) -> Vec<Statement<'a>> {
        let ts = self.ts;

        if let Some(value) = self.read_expression(ty) {
            return vec![ts.create_const(target, None, value)];
        }

        match ty {
            TypeShape::List(item, length) => {
                let len_expr = self.create_length_read_expr(self.resolve_length(*length), *length);

                match ListEncoding::resolve(item) {
                    ListEncoding::PackedBool => {
                        vec![ts.create_const(
                            target,
                            None,
                            self.create_reader_call("readBoolList", vec![len_expr]),
                        )]
                    }
                    ListEncoding::PackedNullableBool => {
                        vec![ts.create_const(
                            target,
                            None,
                            self.create_reader_call("readNullableBoolList", vec![len_expr]),
                        )]
                    }
                    ListEncoding::PresenceBitset => {
                        let TypeShape::Nullable(inner) = item.as_ref() else {
                            unreachable!("PresenceBitset is always Nullable");
                        };
                        let total = self.create_local("total");
                        let bits = self.create_local("bits");
                        let index = self.create_local("index");
                        let cond = ts.create_binary(
                            ts.wrap_in_parentheses(ts.create_binary(
                                ts.create_non_null(ts.create_index(
                                    ts.create_id(&bits),
                                    ts.create_binary(
                                        ts.create_id(&index),
                                        BinaryOperator::ShiftRightZeroFill,
                                        ts.create_number_literal(3),
                                    ),
                                )),
                                BinaryOperator::BitwiseAnd,
                                ts.wrap_in_parentheses(ts.create_binary(
                                    ts.create_number_literal(1),
                                    BinaryOperator::ShiftLeft,
                                    ts.wrap_in_parentheses(ts.create_binary(
                                        ts.create_id(&index),
                                        BinaryOperator::BitwiseAnd,
                                        ts.create_number_literal(7),
                                    )),
                                )),
                            )),
                            BinaryOperator::StrictInequality,
                            ts.create_number_literal(0),
                        );
                        let push_present = match self.read_expression(inner) {
                            Some(val) => vec![ts.create_expression_statement(
                                ts.create_method_call(ts.create_id(target), PUSH, vec![val]),
                            )],
                            None => {
                                let local = self.create_local(ITEM);
                                let mut b = self.read_value(inner, &local);

                                b.push(ts.create_expression_statement(ts.create_method_call(
                                    ts.create_id(target),
                                    PUSH,
                                    vec![ts.create_id(&local)],
                                )));

                                b
                            }
                        };
                        let push_null =
                            vec![ts.create_expression_statement(ts.create_method_call(
                                ts.create_id(target),
                                PUSH,
                                vec![ts.create_null_literal()],
                            ))];
                        let body = vec![ts.create_if(cond, push_present, Some(push_null))];
                        let mut statements = vec![
                            ts.create_const(&total, None, len_expr),
                            ts.create_const(
                                &bits,
                                None,
                                self.create_reader_call(
                                    "readPresenceBits",
                                    vec![ts.create_id(&total)],
                                ),
                            ),
                            ts.create_const(
                                target,
                                Some(self.types.map_type(ty)),
                                ts.create_array_literal(Vec::new()),
                            ),
                        ];
                        // Loop `index` from 0 to `total`: reuse `create_item_loop` with `index = 0..total`!
                        let loop_idx = self.create_local("i");
                        let mut full_body = vec![ts.create_const(
                            &index,
                            None,
                            ts.create_binary(
                                ts.create_id(&total),
                                BinaryOperator::Subtraction,
                                ts.create_id(&loop_idx),
                            ),
                        )];

                        full_body.extend(body);
                        // Wait: `create_repeat` counts DOWN (`for (let c = total; c > 0; c--)`), so `total - c` counts UP `0, 1, ..., total - 1`!
                        statements.extend(self.create_item_loop(
                            Side::Reader,
                            self.requires(item),
                            full_body,
                            |b| ts.create_repeat(&loop_idx, ts.create_id(&total), b),
                        ));

                        statements
                    }
                    ListEncoding::Items => {
                        if !self.requires(item)
                            && let Some(bulk) = Self::bulk_list_read_method(item)
                        {
                            return vec![ts.create_const(
                                target,
                                None,
                                self.create_reader_call(bulk, vec![len_expr]),
                            )];
                        }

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

                        statements.extend(self.create_item_loop(
                            Side::Reader,
                            self.requires(item),
                            body,
                            |body| ts.create_repeat(&count, len_expr, body),
                        ));

                        statements
                    }
                }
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
                let start = self.create_length_read_expr(self.resolve_length(*length), *length);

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

    fn bulk_list_read_method(item: &TypeShape<'_>) -> Option<&'static str> {
        match item {
            TypeShape::Number(NumberKind::U8, bounds) if bounds.is_any() => Some("readU8List"),
            TypeShape::Number(NumberKind::I8, bounds) if bounds.is_any() => Some("readI8List"),
            TypeShape::Number(NumberKind::F32, bounds) if bounds.is_any() => Some("readF32List"),
            TypeShape::Number(NumberKind::F64, bounds) if bounds.is_any() => Some("readF64List"),
            TypeShape::Number(NumberKind::Fixed32, bounds) if bounds.is_any() => {
                Some("readFixed32List")
            }
            TypeShape::Number(NumberKind::Fixed64, bounds) if bounds.is_any() => {
                Some("readFixed64List")
            }
            _ => None,
        }
    }
}
