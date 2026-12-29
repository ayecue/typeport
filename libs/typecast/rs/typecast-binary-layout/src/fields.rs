use typedef_schema::{
    AdditionTable, Field, NumberKind, Schema, TypeKind, TypeRef, TypeShape, Value,
};

use crate::{IntEncoding, LengthEncoding, TagPlan};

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

/// A contiguous `width`-bit field (1..=4 bits) wholly contained within a single flag unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BitField {
    pub unit: usize,
    pub shift: u8,
    pub width: u8,
}

impl BitField {
    #[must_use]
    pub const fn value_mask(self) -> u16 {
        (1u16 << self.width) - 1
    }

    #[must_use]
    pub const fn unit_mask(self) -> u16 {
        self.value_mask() << self.shift
    }
}

/// One enclosing local `flatten` hop from the owning struct to a merged leaf field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlattenSegment<'d> {
    pub field_name: &'d str,
    pub struct_name: &'d str,
    pub position: usize,
}

/// Fixed-width payload field positioned in a block's contiguous fixed prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedField {
    /// Index into [`BlockPlan::fields`].
    pub index: usize,
    /// Byte offset from the start of the fixed payload region (immediately after flag units).
    pub offset: usize,
    /// Constant encoded byte width (`0` for statically constant integers / 1-member enums / `bytes(0..=0)`).
    pub size: usize,
}

/// Fields grouped by introduction minor (ascending); each minor has at most one block.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldsPlan<'d> {
    /// Original unexpanded fields of this struct/variant in declaration order (before local `flatten` merging).
    pub direct_fields: Vec<&'d Field>,
    pub blocks: Vec<BlockPlan<'d>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockPlan<'d> {
    pub since: u16,
    /// Logical fields in this minor block in declaration order.
    pub fields: Vec<FieldPlan<'d>>,
    /// One valid-bit mask per flag unit; readers reject bits outside them.
    pub flags: Vec<u16>,
    /// One canonical-pair mask per flag unit: for each set bit `b`, `bit b == 0 && bit (b+1) == 1` is invalid.
    pub canonical_pairs: Vec<u16>,
    /// Required fixed-width payload fields written/read immediately after `flags` in a single contiguous slice.
    pub fixed_fields: Vec<FixedField>,
    /// Total fixed payload bytes immediately after `flags`.
    pub fixed_bytes: usize,
    /// Indices into `fields` of variable-width / optional / nullable / imported-flatten payload fields in wire order.
    pub tail_fields: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldPlan<'d> {
    pub field: &'d Field,
    /// Path of enclosing local `flatten` fields (empty for direct or inherited fields).
    pub flatten_path: Vec<FlattenSegment<'d>>,
    /// Zero-based index within the declaring struct (or subset plan).
    pub position: usize,
    pub ty: TypeShape<'d>,
    pub presence: Presence,
    pub value: FieldValue<'d>,
    /// Used when an older sender omits the field's block.
    pub default: Option<Value>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Required,
    Optional(Bit),
    Nullable(Bit),
    /// Two consecutive bits in the same unit: `present` (bit `b`) and `non_null` (bit `b + 1`).
    OptionalNullable {
        present: Bit,
        non_null: Bit,
    },
    /// `x?: bool?` packed into 2 bits in the same unit: `00`=absent, `01`=null, `10`=false, `11`=true.
    OptionalNullableBool(BitField),
}

impl FieldPlan<'_> {
    #[must_use]
    pub fn is_omittable(&self) -> bool {
        self.field.optional || self.default.is_some()
    }

    /// Full validation path from the outermost struct to this field.
    #[must_use]
    pub fn validation_path(&self) -> Vec<usize> {
        let mut path: Vec<usize> = self
            .flatten_path
            .iter()
            .map(|segment| segment.position)
            .collect();

        path.push(self.position);

        path
    }
}

impl Presence {
    #[must_use]
    pub const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }

    #[must_use]
    pub const fn present_bit(self) -> Option<Bit> {
        match self {
            Self::Optional(bit) | Self::OptionalNullable { present: bit, .. } => Some(bit),
            Self::Required | Self::Nullable(_) | Self::OptionalNullableBool(_) => None,
        }
    }

    #[must_use]
    pub const fn non_null_bit(self) -> Option<Bit> {
        match self {
            Self::Nullable(bit) | Self::OptionalNullable { non_null: bit, .. } => Some(bit),
            Self::Required | Self::Optional(_) | Self::OptionalNullableBool(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue<'d> {
    /// Boolean value stored in a single flag bit (`x: bool`, `x?: bool`, `x: bool?`).
    Flag(Bit),
    /// `x?: bool?` stored in `Presence::OptionalNullableBool` (2 bits, no payload bytes).
    PackedOptionalNullableBool,
    /// Required non-nullable integer with `1 <= max - min <= 15` packed into 1..=4 bits of the header.
    PackedInt {
        kind: NumberKind,
        bits: BitField,
        min: i128,
        span: u8,
    },
    /// Non-header value encoded in the fixed prefix or variable tail.
    Value(TypeShape<'d>),
    /// Imported flattened struct (retains its own minor boundary and `ImportMinorMapping`).
    Flatten {
        name: &'d str,
        fields: FieldsPlan<'d>,
    },
}

struct ExpandedField<'d> {
    field: &'d Field,
    since: u16,
    position: usize,
    flatten_path: Vec<FlattenSegment<'d>>,
    imported_flatten: bool,
}

impl<'d> FieldsPlan<'d> {
    pub(crate) fn new(
        schema: &'d Schema,
        additions: &AdditionTable,
        flag_width: FlagWidth,
        fields: &[&'d Field],
    ) -> Self {
        let mut expanded = Vec::new();

        Self::expand_fields(schema, additions, fields, &mut Vec::new(), &mut expanded);

        // Stably group by introduction minor ascending so `extends` and local `flatten` never
        // split minor-0 fields across multiple blocks when a parent/flattened struct adds fields.
        expanded.sort_by_key(|entry| entry.since);

        let mut blocks: Vec<BlockPlan<'d>> = Vec::new();
        let mut start = 0;

        while start < expanded.len() {
            let since = expanded[start].since;
            let end = expanded[start..]
                .iter()
                .position(|entry| entry.since != since)
                .map_or(expanded.len(), |offset| start + offset);

            blocks.push(BlockPlan::new(
                schema,
                additions,
                flag_width,
                since,
                &expanded[start..end],
            ));
            start = end;
        }

        Self {
            direct_fields: fields.to_vec(),
            blocks,
        }
    }

    fn expand_fields(
        schema: &'d Schema,
        additions: &AdditionTable,
        fields: &[&'d Field],
        path: &mut Vec<FlattenSegment<'d>>,
        out: &mut Vec<ExpandedField<'d>>,
    ) {
        for (position, &field) in fields.iter().enumerate() {
            if field.flatten {
                let TypeRef::Declaration(name) = &field.ty else {
                    unreachable!("the schema check flattens only structs");
                };
                let Some(declaration) = schema.find_declaration(name) else {
                    unreachable!("the schema check flattens only structs");
                };

                if declaration.origin.is_none() {
                    path.push(FlattenSegment {
                        field_name: &field.name,
                        struct_name: name,
                        position,
                    });

                    let inner = schema.resolve_struct_fields(declaration);

                    Self::expand_fields(schema, additions, &inner, path, out);
                    path.pop();
                    continue;
                }

                out.push(ExpandedField {
                    field,
                    since: additions.resolve_field_minor(field),
                    position,
                    flatten_path: path.clone(),
                    imported_flatten: true,
                });
                continue;
            }

            out.push(ExpandedField {
                field,
                since: additions.resolve_field_minor(field),
                position,
                flatten_path: path.clone(),
                imported_flatten: false,
            });
        }
    }

    fn flatten_imported(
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

struct BitAllocator {
    unit_bits: usize,
    bits: usize,
}

impl BitAllocator {
    fn new(flag_width: FlagWidth) -> Self {
        Self {
            unit_bits: usize::from(flag_width.bits()),
            bits: 0,
        }
    }

    fn alloc_bit(&mut self) -> Bit {
        let bit = Bit {
            unit: self.bits / self.unit_bits,
            mask: 1 << (self.bits % self.unit_bits),
        };

        self.bits += 1;

        bit
    }

    /// Allocates `width` consecutive bits within a single flag unit.
    fn alloc_field(&mut self, width: u8) -> BitField {
        let width_usize = usize::from(width);

        assert!(width_usize <= self.unit_bits);

        let rem = self.bits % self.unit_bits;

        if rem + width_usize > self.unit_bits {
            self.bits += self.unit_bits - rem;
        }

        let unit = self.bits / self.unit_bits;
        let shift = u8::try_from(self.bits % self.unit_bits).expect("shift < 16");

        self.bits += width_usize;

        BitField { unit, shift, width }
    }

    /// Allocates a consecutive `(outer, inner)` pair within the same unit when `unit_bits >= 2`.
    fn alloc_pair(&mut self) -> (Bit, Bit, bool) {
        if self.unit_bits >= 2 {
            let field = self.alloc_field(2);
            let outer = Bit {
                unit: field.unit,
                mask: 1 << field.shift,
            };
            let inner = Bit {
                unit: field.unit,
                mask: 1 << (field.shift + 1),
            };

            (outer, inner, true)
        } else {
            let outer = self.alloc_bit();
            let inner = self.alloc_bit();

            (outer, inner, false)
        }
    }

    fn unit_count(&self) -> usize {
        self.bits.div_ceil(self.unit_bits)
    }
}

impl<'d> BlockPlan<'d> {
    fn new(
        schema: &'d Schema,
        additions: &AdditionTable,
        flag_width: FlagWidth,
        since: u16,
        entries: &[ExpandedField<'d>],
    ) -> Self {
        let mut allocator = BitAllocator::new(flag_width);
        let mut canonical_pair_bits: Vec<Bit> = Vec::new();
        let unit_bits = flag_width.bits();

        let fields: Vec<FieldPlan<'d>> = entries
            .iter()
            .map(|entry| {
                let field = entry.field;
                let ty = schema.resolve_shape(&field.ty);

                if entry.imported_flatten {
                    return FieldPlan {
                        field,
                        flatten_path: entry.flatten_path.clone(),
                        position: entry.position,
                        presence: Presence::Required,
                        value: FieldsPlan::flatten_imported(
                            schema, additions, flag_width, &field.ty,
                        ),
                        ty,
                        default: None,
                    };
                }

                let optional = field.optional;
                let nullable = field.ty.is_nullable();
                let is_bool = matches!(ty.non_null(), TypeShape::Bool);

                let (presence, value) = match (optional, nullable, is_bool) {
                    // `x?: bool?`: pack all 4 states into 2 bits (00=absent, 01=null, 10=false, 11=true).
                    (true, true, true) if unit_bits >= 2 => {
                        let bits = allocator.alloc_field(2);

                        (
                            Presence::OptionalNullableBool(bits),
                            FieldValue::PackedOptionalNullableBool,
                        )
                    }
                    // Fallback only for synthetic FlagWidth(1) tests.
                    (true, true, true) => {
                        let present = allocator.alloc_bit();
                        let non_null = allocator.alloc_bit();
                        let flag = allocator.alloc_bit();

                        (
                            Presence::OptionalNullable { present, non_null },
                            FieldValue::Flag(flag),
                        )
                    }
                    // `x?: bool` or `x: bool?`: consecutive 2-bit pair (outer, value) with canonical check.
                    (true, false, true) => {
                        let (present, flag, same_unit) = allocator.alloc_pair();

                        if same_unit {
                            canonical_pair_bits.push(present);
                        }

                        (Presence::Optional(present), FieldValue::Flag(flag))
                    }
                    (false, true, true) => {
                        let (non_null, flag, same_unit) = allocator.alloc_pair();

                        if same_unit {
                            canonical_pair_bits.push(non_null);
                        }

                        (Presence::Nullable(non_null), FieldValue::Flag(flag))
                    }
                    // `x: bool`: 1 bit.
                    (false, false, true) => {
                        (Presence::Required, FieldValue::Flag(allocator.alloc_bit()))
                    }
                    // `x?: T?` (non-bool): consecutive 2-bit pair (present, non_null) with canonical check.
                    (true, true, false) => {
                        let (present, non_null, same_unit) = allocator.alloc_pair();

                        if same_unit {
                            canonical_pair_bits.push(present);
                        }

                        (
                            Presence::OptionalNullable { present, non_null },
                            FieldValue::Value(ty.non_null().clone()),
                        )
                    }
                    // `x?: T` (non-bool).
                    (true, false, false) => (
                        Presence::Optional(allocator.alloc_bit()),
                        FieldValue::Value(ty.non_null().clone()),
                    ),
                    // `x: T?` (non-bool).
                    (false, true, false) => (
                        Presence::Nullable(allocator.alloc_bit()),
                        FieldValue::Value(ty.non_null().clone()),
                    ),
                    // Required non-nullable non-bool: check for sub-byte bounded int (`1 <= span <= 15`).
                    (false, false, false) => {
                        if let TypeShape::Number(kind, bounds) = ty.non_null()
                            && let Some((min, span, bits)) =
                                IntEncoding::sub_byte_range(*kind, bounds)
                            && bits <= unit_bits
                        {
                            let bit_field = allocator.alloc_field(bits);

                            (
                                Presence::Required,
                                FieldValue::PackedInt {
                                    kind: *kind,
                                    bits: bit_field,
                                    min,
                                    span,
                                },
                            )
                        } else {
                            (Presence::Required, FieldValue::Value(ty.non_null().clone()))
                        }
                    }
                };

                FieldPlan {
                    field,
                    flatten_path: entry.flatten_path.clone(),
                    position: entry.position,
                    ty,
                    presence,
                    value,
                    default: schema.resolve_default(field),
                }
            })
            .collect();

        let unit_count = allocator.unit_count();
        let mut flags = vec![0u16; unit_count];
        let mut canonical_pairs = vec![0u16; unit_count];

        for field in &fields {
            match field.presence {
                Presence::Required => {}
                Presence::Optional(bit) | Presence::Nullable(bit) => {
                    flags[bit.unit] |= bit.mask;
                }
                Presence::OptionalNullable { present, non_null } => {
                    flags[present.unit] |= present.mask;
                    flags[non_null.unit] |= non_null.mask;
                }
                Presence::OptionalNullableBool(bits) => {
                    flags[bits.unit] |= bits.unit_mask();
                }
            }

            match field.value {
                FieldValue::Flag(bit) => {
                    flags[bit.unit] |= bit.mask;
                }
                FieldValue::PackedInt { bits, .. } => {
                    flags[bits.unit] |= bits.unit_mask();
                }
                FieldValue::PackedOptionalNullableBool
                | FieldValue::Value(_)
                | FieldValue::Flatten { .. } => {}
            }
        }

        for bit in canonical_pair_bits {
            canonical_pairs[bit.unit] |= bit.mask;
        }

        // Partition non-header payload fields into fixed-prefix (required, statically fixed-width)
        // and variable tail.
        let mut fixed_fields = Vec::new();
        let mut tail_fields = Vec::new();
        let mut fixed_bytes = 0usize;

        for (index, field) in fields.iter().enumerate() {
            match &field.value {
                FieldValue::Flag(_)
                | FieldValue::PackedOptionalNullableBool
                | FieldValue::PackedInt { .. } => {}
                FieldValue::Flatten { .. } => {
                    tail_fields.push(index);
                }
                FieldValue::Value(shape) => {
                    if field.presence.is_required()
                        && let Some(size) = Self::resolve_fixed_field_size(schema, additions, shape)
                    {
                        fixed_fields.push(FixedField {
                            index,
                            offset: fixed_bytes,
                            size,
                        });
                        fixed_bytes += size;
                    } else {
                        tail_fields.push(index);
                    }
                }
            }
        }

        Self {
            since,
            fields,
            flags,
            canonical_pairs,
            fixed_fields,
            fixed_bytes,
            tail_fields,
        }
    }

    fn resolve_fixed_field_size(
        schema: &Schema,
        additions: &AdditionTable,
        shape: &TypeShape<'_>,
    ) -> Option<usize> {
        match shape {
            TypeShape::Number(kind, bounds) => {
                IntEncoding::resolve(*kind, bounds).fixed_byte_size()
            }
            TypeShape::Bytes(length) => match LengthEncoding::resolve(*length) {
                LengthEncoding::Exact(size) => usize::try_from(size).ok(),
                _ => None,
            },
            TypeShape::Enumeration(name) => {
                let declaration = schema.find_declaration(name)?;
                let TypeKind::Enumeration(members) = &declaration.kind else {
                    return None;
                };
                let tag = TagPlan::from_minors(
                    members
                        .iter()
                        .map(|member| additions.resolve_member_minor(member)),
                );

                tag.constant_width().map(crate::TagWidth::byte_size)
            }
            _ => None,
        }
    }
}
