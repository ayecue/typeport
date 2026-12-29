use typedef_schema::{Length, NumberKind, Range, Schema, TypeShape, Value};

/// Wire width of a union variant index or dense enumeration ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TagWidth {
    /// Single variant/member: 0 bytes on the wire.
    Zero,
    /// 2..=256 variants/members: 1-byte `u8`.
    U8,
    /// 257..=65,536 members: 2-byte little-endian `u16`.
    U16,
    /// >65,536 members: 4-byte little-endian `u32`.
    U32,
}

impl TagWidth {
    #[must_use]
    pub const fn for_count(count: usize) -> Self {
        match count {
            0 | 1 => Self::Zero,
            2..=256 => Self::U8,
            257..=65_536 => Self::U16,
            _ => Self::U32,
        }
    }

    #[must_use]
    pub const fn byte_size(self) -> usize {
        match self {
            Self::Zero => 0,
            Self::U8 => 1,
            Self::U16 => 2,
            Self::U32 => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagWidthTransition {
    pub since: u16,
    pub width: TagWidth,
}

/// Tag width schedule across minor versions of a union or enumeration.
///
/// For types that never cross a width boundary (`1->2`, `256->257`, `65536->65537`) in a minor,
/// `widths` contains a single entry at `since = 0` and [`Self::constant_width`] returns `Some`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagPlan {
    pub widths: Vec<TagWidthTransition>,
}

impl TagPlan {
    #[must_use]
    pub fn from_minors(minors: impl IntoIterator<Item = u16>) -> Self {
        let mut counts: std::collections::BTreeMap<u16, usize> = std::collections::BTreeMap::new();

        for minor in minors {
            *counts.entry(minor).or_default() += 1;
        }

        let mut total = 0usize;
        let mut widths: Vec<TagWidthTransition> = Vec::new();
        let initial = counts.remove(&0).unwrap_or(0);

        total += initial;

        let mut current = TagWidth::for_count(total);

        widths.push(TagWidthTransition {
            since: 0,
            width: current,
        });

        for (minor, added) in counts {
            total += added;

            let next = TagWidth::for_count(total);

            if next != current {
                widths.push(TagWidthTransition {
                    since: minor,
                    width: next,
                });
                current = next;
            }
        }

        Self { widths }
    }

    /// Returns the tag width when it is invariant across all minor versions.
    #[must_use]
    pub fn constant_width(&self) -> Option<TagWidth> {
        match self.widths.as_slice() {
            [only] => Some(only.width),
            _ => None,
        }
    }

    #[must_use]
    pub fn max_width(&self) -> TagWidth {
        self.widths
            .last()
            .map_or(TagWidth::Zero, |transition| transition.width)
    }

    #[must_use]
    pub fn width_at(&self, minor: u16) -> TagWidth {
        let mut width = TagWidth::Zero;

        for transition in &self.widths {
            if minor >= transition.since {
                width = transition.width;
            } else {
                break;
            }
        }

        width
    }
}

/// Specialized wire encoding of a numeric type derived from its [`NumberKind`] and [`Range`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntEncoding {
    /// `min == max`: 0 bytes on the wire; value is statically known.
    Constant(i128),
    /// 1-byte unsigned (`value - min`). When `min == 0`, raw `u8`.
    FixedU8 { min: i128 },
    /// Unbounded `i8`: raw 1-byte two's-complement signed byte.
    FixedI8,
    /// 2-byte little-endian unsigned (`value - min`).
    FixedU16 { min: i128 },
    /// 4-byte little-endian (`fixed32`).
    Fixed32,
    /// 8-byte little-endian (`fixed64`).
    Fixed64,
    /// 4-byte IEEE-754 little-endian (`f32`).
    F32,
    /// 8-byte IEEE-754 little-endian (`f64`).
    F64,
    /// Unsigned prefix-varint storing `value - min` (raw unsigned prefix-varint when `min == 0`).
    UnsignedVarint { min: i128 },
    /// Unsigned prefix-varint storing `max - value` for non-positive signed ranges (`..=max`, `max <= 0`).
    NegatedVarint { max: i128 },
    /// Zigzag prefix-varint for unbounded or two-sided signed ranges.
    ZigzagVarint,
}

impl IntEncoding {
    #[must_use]
    pub fn resolve(kind: NumberKind, bounds: &Range) -> Self {
        match kind {
            NumberKind::F32 => return Self::F32,
            NumberKind::F64 => return Self::F64,
            NumberKind::Fixed32 => return Self::Fixed32,
            NumberKind::Fixed64 => return Self::Fixed64,
            _ => {}
        }

        if bounds.is_any() {
            return match kind {
                NumberKind::U8 => Self::FixedU8 { min: 0 },
                NumberKind::I8 => Self::FixedI8,
                NumberKind::U16 | NumberKind::U32 | NumberKind::U64 => {
                    Self::UnsignedVarint { min: 0 }
                }
                NumberKind::I16 | NumberKind::I32 | NumberKind::I64 => Self::ZigzagVarint,
                NumberKind::F32 | NumberKind::F64 | NumberKind::Fixed32 | NumberKind::Fixed64 => {
                    unreachable!("handled above")
                }
            };
        }

        let (type_min, type_max) = Self::type_limits(kind);
        let (opt_min, opt_max) = Self::resolve_i128_bounds(kind, bounds);
        let eff_min = opt_min.unwrap_or(type_min);
        let eff_max = opt_max.unwrap_or(type_max);

        if eff_min == eff_max {
            return Self::Constant(eff_min);
        }

        let span = eff_max.abs_diff(eff_min);

        if span <= u128::from(u8::MAX) {
            if kind == NumberKind::I8
                && eff_min == i128::from(i8::MIN)
                && eff_max == i128::from(i8::MAX)
            {
                return Self::FixedI8;
            }

            return Self::FixedU8 { min: eff_min };
        }

        if span <= u128::from(u16::MAX) && (eff_min >= 128 || eff_max > 16_383 || eff_min < -64) {
            return Self::FixedU16 { min: eff_min };
        }

        if eff_min >= 0 {
            return Self::UnsignedVarint { min: eff_min };
        }

        if let Some(max) = opt_max
            && max <= 0
        {
            return Self::NegatedVarint { max };
        }

        Self::ZigzagVarint
    }

    /// Returns `(min, span, bit_width)` when a bounded integer fits in 1..=4 bits (`1 <= span <= 15`).
    #[must_use]
    pub fn sub_byte_range(kind: NumberKind, bounds: &Range) -> Option<(i128, u8, u8)> {
        if bounds.is_any()
            || matches!(
                kind,
                NumberKind::F32 | NumberKind::F64 | NumberKind::Fixed32 | NumberKind::Fixed64
            )
        {
            return None;
        }

        let (type_min, type_max) = Self::type_limits(kind);
        let (opt_min, opt_max) = Self::resolve_i128_bounds(kind, bounds);
        let eff_min = opt_min.unwrap_or(type_min);
        let eff_max = opt_max.unwrap_or(type_max);
        let span = eff_max.abs_diff(eff_min);

        if span == 0 || span > 15 {
            return None;
        }

        let span = u8::try_from(span).expect("span <= 15");
        let bits = match span {
            1 => 1,
            2..=3 => 2,
            4..=7 => 3,
            8..=15 => 4,
            _ => unreachable!("span in 1..=15"),
        };

        Some((eff_min, span, bits))
    }

    /// Fixed byte size on the wire when this encoding does not depend on runtime values.
    #[must_use]
    pub const fn fixed_byte_size(self) -> Option<usize> {
        match self {
            Self::Constant(_) => Some(0),
            Self::FixedU8 { .. } | Self::FixedI8 => Some(1),
            Self::FixedU16 { .. } => Some(2),
            Self::Fixed32 | Self::F32 => Some(4),
            Self::Fixed64 | Self::F64 => Some(8),
            Self::UnsignedVarint { .. } | Self::NegatedVarint { .. } | Self::ZigzagVarint => None,
        }
    }

    fn type_limits(kind: NumberKind) -> (i128, i128) {
        match kind {
            NumberKind::U8 => (0, i128::from(u8::MAX)),
            NumberKind::U16 => (0, i128::from(u16::MAX)),
            NumberKind::U32 | NumberKind::Fixed32 => (0, i128::from(u32::MAX)),
            NumberKind::U64 | NumberKind::Fixed64 => (0, i128::from(u64::MAX)),
            NumberKind::I8 => (i128::from(i8::MIN), i128::from(i8::MAX)),
            NumberKind::I16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
            NumberKind::I32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
            NumberKind::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
            NumberKind::F32 | NumberKind::F64 => (0, 0),
        }
    }

    fn resolve_i128_bounds(kind: NumberKind, bounds: &Range) -> (Option<i128>, Option<i128>) {
        let Ok((min, max)) = Schema::resolve_bounds(kind, bounds) else {
            return (None, None);
        };

        (
            min.as_ref().and_then(Self::value_to_i128),
            max.as_ref().and_then(Self::value_to_i128),
        )
    }

    fn value_to_i128(value: &Value) -> Option<i128> {
        match *value {
            Value::Integer(n) => Some(n),
            _ => None,
        }
    }
}

/// Specialized wire encoding of a length prefix derived from [`Length`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthEncoding {
    /// `min == max`: 0 bytes on the wire.
    Exact(u32),
    /// `max - min <= 255`: 1-byte `u8` storing `len - min`.
    FixedU8 { min: u32 },
    /// `max - min <= 65535 && min >= 128`: 2-byte little-endian `u16` storing `len - min`.
    FixedU16 { min: u32 },
    /// `min > 0`: prefix-varint storing `len - min`.
    OffsetVaruint { min: u32 },
    /// Standard prefix-varint storing `len`.
    Varuint,
}

impl LengthEncoding {
    /// Resolves length-prefix encoding for `bytes`, `list`, `record`, and `string<utf8>`.
    #[must_use]
    pub const fn resolve(length: Length) -> Self {
        match length.max {
            Some(max) if max == length.min => Self::Exact(length.min),
            Some(max) if max - length.min <= u8::MAX as u32 => Self::FixedU8 { min: length.min },
            Some(max) if max - length.min <= u16::MAX as u32 && length.min >= 128 => {
                Self::FixedU16 { min: length.min }
            }
            _ if length.min > 0 => Self::OffsetVaruint { min: length.min },
            _ => Self::Varuint,
        }
    }

    /// Resolves code-unit length-prefix encoding for `string<utf16le>`.
    ///
    /// Length requirements count UTF-8 bytes, while the wire length counts UTF-16 code units.
    /// Since `utf16_units <= utf8_bytes` always holds, `max == 0` guarantees 0 units and
    /// `max <= 255` guarantees `utf16_units <= 255`.
    #[must_use]
    pub const fn resolve_utf16_le(length: Length) -> Self {
        match length.max {
            Some(0) => Self::Exact(0),
            Some(max) if max <= u8::MAX as u32 => Self::FixedU8 { min: 0 },
            _ => Self::Varuint,
        }
    }

    /// Maximum wire byte width of the length prefix itself.
    #[must_use]
    pub const fn max_prefix_bytes(self) -> usize {
        match self {
            Self::Exact(_) => 0,
            Self::FixedU8 { .. } => 1,
            Self::FixedU16 { .. } => 2,
            Self::OffsetVaruint { .. } | Self::Varuint => 5,
        }
    }
}

/// Wire body layout of a `list<T>` after its length prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEncoding {
    /// Standard item-by-item (or bulk fixed-width) elements.
    Items,
    /// `list<bool>`: `ceil(count / 8)` LSB-first bit-packed bytes.
    PackedBool,
    /// `list<bool?>`: `ceil(count / 4)` 2-bit packed bytes (`00`=null, `10`=false, `11`=true).
    PackedNullableBool,
    /// `list<T?>` (`T != bool`): `ceil(count / 8)` presence bitset bytes followed by present `T` items.
    PresenceBitset,
}

impl ListEncoding {
    #[must_use]
    pub fn resolve(item: &TypeShape<'_>) -> Self {
        match item {
            TypeShape::Bool => Self::PackedBool,
            TypeShape::Nullable(inner) if matches!(**inner, TypeShape::Bool) => {
                Self::PackedNullableBool
            }
            TypeShape::Nullable(_) => Self::PresenceBitset,
            _ => Self::Items,
        }
    }
}
