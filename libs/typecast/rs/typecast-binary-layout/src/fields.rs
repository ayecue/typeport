use typedef_schema::{AdditionTable, Field, Schema, TypeRef, TypeShape, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagWidth {
    bits: u8,
}

impl FlagWidth {
    pub const BYTE: Self = Self::new(8);

    /// # Panics
    ///
    /// When `bits` is 0 or more than the 16 a `u16` mask carries.
    #[must_use]
    pub const fn new(bits: u8) -> Self {
        assert!(bits > 0 && bits <= 16, "a flag unit carries 1 to 16 bits");

        Self { bits }
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.bits
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bit {
    pub unit: usize,
    pub mask: u16,
}

/// Consecutive fields introduced in the same minor share a block in encoding order.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldsPlan<'d> {
    pub blocks: Vec<BlockPlan<'d>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockPlan<'d> {
    pub since: u16,
    pub fields: Vec<FieldPlan<'d>>,
    /// One mask per flag unit; readers reject bits outside them.
    pub flags: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldPlan<'d> {
    pub field: &'d Field,
    /// Zero-based index across all blocks of this plan, including when planning a subset.
    pub position: usize,
    pub ty: TypeShape<'d>,
    pub presence: Presence,
    pub value: FieldValue<'d>,
    /// Used when an older sender omits the field's block.
    pub default: Option<Value>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Presence {
    pub present: Option<Bit>,
    pub non_null: Option<Bit>,
}

impl FieldPlan<'_> {
    #[must_use]
    pub fn is_omittable(&self) -> bool {
        self.field.optional || self.default.is_some()
    }
}

impl Presence {
    #[must_use]
    pub fn is_required(self) -> bool {
        self.present.is_none() && self.non_null.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue<'d> {
    Flag(Bit),
    /// Non-Boolean value after the flag units.
    Value(TypeShape<'d>),
    Flatten {
        name: &'d str,
        fields: FieldsPlan<'d>,
    },
}

impl<'d> FieldsPlan<'d> {
    pub(crate) fn new(
        schema: &'d Schema,
        additions: &AdditionTable,
        flag_width: FlagWidth,
        fields: &[&'d Field],
    ) -> Self {
        let mut blocks: Vec<BlockPlan<'d>> = Vec::new();
        let mut start = 0;

        while start < fields.len() {
            let since = additions.resolve_field_minor(fields[start]);
            let end = fields[start..]
                .iter()
                .position(|field| additions.resolve_field_minor(field) != since)
                .map_or(fields.len(), |end| start + end);

            blocks.push(BlockPlan::new(
                schema,
                additions,
                flag_width,
                since,
                &fields[start..end],
                start,
            ));
            start = end;
        }

        Self { blocks }
    }

    fn flatten(
        schema: &'d Schema,
        additions: &AdditionTable,
        flag_width: FlagWidth,
        ty: &'d TypeRef,
    ) -> FieldValue<'d> {
        let TypeRef::Declaration(name) = ty else {
            unreachable!("the schema check flattens only structs");
        };
        let Some(declaration) = schema.find_declaration(name) else {
            unreachable!("the schema check flattens only structs");
        };

        FieldValue::Flatten {
            name,
            fields: Self::new(
                schema,
                additions,
                flag_width,
                &schema.resolve_struct_fields(declaration),
            ),
        }
    }

    pub fn fields(&self) -> impl Iterator<Item = &FieldPlan<'d>> {
        self.blocks.iter().flat_map(|block| &block.fields)
    }

    #[must_use]
    pub fn properties(&self) -> Vec<&FieldPlan<'d>> {
        let mut properties = Vec::new();

        for field in self.fields() {
            match &field.value {
                FieldValue::Flatten { fields, .. } => properties.extend(fields.properties()),
                _ => properties.push(field),
            }
        }

        properties
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}

impl<'d> BlockPlan<'d> {
    fn new(
        schema: &'d Schema,
        additions: &AdditionTable,
        flag_width: FlagWidth,
        since: u16,
        fields: &[&'d Field],
        first: usize,
    ) -> Self {
        let unit_bits = usize::from(flag_width.bits());
        let mut bits = 0;
        let mut next = || {
            let bit = Bit {
                unit: bits / unit_bits,
                mask: 1 << (bits % unit_bits),
            };

            bits += 1;

            bit
        };
        let fields: Vec<FieldPlan<'d>> = fields
            .iter()
            .copied()
            .enumerate()
            .map(|(index, field)| {
                let position = first + index;
                let ty = schema.resolve_shape(&field.ty);

                if field.flatten {
                    return FieldPlan {
                        field,
                        position,
                        presence: Presence::default(),
                        value: FieldsPlan::flatten(schema, additions, flag_width, &field.ty),
                        ty,
                        default: None,
                    };
                }

                let presence = Presence {
                    present: field.optional.then(&mut next),
                    non_null: field.ty.is_nullable().then(&mut next),
                };
                let value = match ty.non_null() {
                    TypeShape::Bool => FieldValue::Flag(next()),
                    shape => FieldValue::Value(shape.clone()),
                };

                FieldPlan {
                    field,
                    position,
                    ty,
                    presence,
                    value,
                    default: schema.resolve_default(field),
                }
            })
            .collect();
        let mut flags = vec![0; bits.div_ceil(unit_bits)];

        for field in &fields {
            let flag = match field.value {
                FieldValue::Flag(bit) => Some(bit),
                _ => None,
            };

            for bit in [field.presence.present, field.presence.non_null, flag]
                .into_iter()
                .flatten()
            {
                flags[bit.unit] |= bit.mask;
            }
        }

        Self {
            since,
            fields,
            flags,
        }
    }
}
