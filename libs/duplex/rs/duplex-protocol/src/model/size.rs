use std::collections::HashSet;

use typecast_binary_layout::{IntEncoding, LengthEncoding, TagWidth};
use typedef_schema::{Field, NumberKind, Payload, Range, TypeDeclaration, TypeKind, TypeRef};

use super::Definition;

const BOOL: u64 = 1;
const CHAR: u64 = 3;
const FLAG_BITS: u64 = 8;

impl Definition {
    #[must_use]
    pub fn compute_max_size(&self, ty: &TypeRef) -> Option<u64> {
        self.compute_max_size_in(ty, true, &mut HashSet::new())
    }

    #[must_use]
    pub fn compute_unspecialized_max_size(&self, ty: &TypeRef) -> Option<u64> {
        self.compute_max_size_in(ty, false, &mut HashSet::new())
    }

    #[must_use]
    pub fn compute_bounded_size(&self, fields: &[Field]) -> u64 {
        self.compute_bounded_size_in(fields, &mut HashSet::new())
    }

    #[must_use]
    pub fn compute_bounded_struct_size(&self, declaration: &TypeDeclaration) -> u64 {
        let mut fields = Vec::new();

        self.collect_struct_fields(declaration, &mut fields);

        self.compute_bounded_field_refs(&fields, &mut HashSet::new())
    }

    fn collect_struct_fields<'d>(
        &'d self,
        declaration: &'d TypeDeclaration,
        out: &mut Vec<&'d Field>,
    ) {
        if let Some(parent) = self.schema.find_parent(declaration) {
            self.collect_struct_fields(parent, out);
        }

        if let TypeKind::Struct { fields, .. } = &declaration.kind {
            for field in fields {
                if field.flatten
                    && let TypeRef::Declaration(target_name) = field.ty.non_null()
                    && let Some(target) = self.schema.find_declaration(target_name)
                    && target.origin.is_none()
                    && matches!(target.kind, TypeKind::Struct { .. })
                {
                    self.collect_struct_fields(target, out);
                    continue;
                }

                out.push(field);
            }
        }
    }

    fn expand_fields<'d>(&'d self, fields: &'d [Field], out: &mut Vec<&'d Field>) {
        for field in fields {
            if field.flatten
                && let TypeRef::Declaration(target_name) = field.ty.non_null()
                && let Some(target) = self.schema.find_declaration(target_name)
                && target.origin.is_none()
                && matches!(target.kind, TypeKind::Struct { .. })
            {
                self.collect_struct_fields(target, out);
                continue;
            }

            out.push(field);
        }
    }

    fn compute_struct_size_in<'d>(
        &'d self,
        declaration: &'d TypeDeclaration,
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        let mut fields = Vec::new();

        self.collect_struct_fields(declaration, &mut fields);

        self.compute_field_refs_size(&fields, path_names)
    }

    fn compute_max_size_in<'d>(
        &'d self,
        ty: &'d TypeRef,
        specialize: bool,
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        let resolve_len = |length: typedef_schema::Length| {
            if specialize {
                LengthEncoding::resolve(length)
            } else {
                LengthEncoding::Varuint
            }
        };
        let resolve_utf16_len = |length: typedef_schema::Length| {
            if specialize {
                LengthEncoding::resolve_utf16_le(length)
            } else {
                LengthEncoding::Varuint
            }
        };

        match ty {
            TypeRef::Bool => Some(BOOL),
            TypeRef::Char => Some(CHAR),
            TypeRef::String(encoding, requirements) => {
                let max = requirements.length.max?;

                match encoding {
                    typedef_schema::StringEncoding::Utf8 => {
                        let prefix =
                            Self::measure_length_prefix(resolve_len(requirements.length), max);

                        Some(prefix + u64::from(max))
                    }
                    typedef_schema::StringEncoding::Utf16Le => {
                        // ASCII is the worst case: one UTF-16 code unit (2 bytes) per UTF-8 byte.
                        let prefix = Self::measure_length_prefix(
                            resolve_utf16_len(requirements.length),
                            max,
                        );

                        Some(prefix + u64::from(max) * 2)
                    }
                }
            }
            TypeRef::Bytes(length) => {
                let max = length.max?;
                let prefix = Self::measure_length_prefix(resolve_len(*length), max);

                Some(prefix + u64::from(max))
            }
            TypeRef::Number(kind, range) => {
                let any = Range::default();

                Some(Self::measure_number(
                    *kind,
                    if specialize { range } else { &any },
                ))
            }
            TypeRef::List(item, length) => {
                let max = length.max?;
                let prefix = Self::measure_length_prefix(resolve_len(*length), max);
                let body = match item.as_ref() {
                    TypeRef::Bool => u64::from(max).div_ceil(8),
                    TypeRef::Nullable(inner) if matches!(inner.as_ref(), TypeRef::Bool) => {
                        u64::from(max).div_ceil(4)
                    }
                    TypeRef::Nullable(inner) => {
                        u64::from(max).div_ceil(8)
                            + u64::from(max)
                                * self.compute_max_size_in(inner, specialize, path_names)?
                    }
                    _ => u64::from(max) * self.compute_max_size_in(item, specialize, path_names)?,
                };

                Some(prefix + body)
            }
            TypeRef::Record { key, value, length } => {
                let max = length.max?;
                let prefix = Self::measure_length_prefix(resolve_len(*length), max);
                let entry = self.compute_max_size_in(key, specialize, path_names)?
                    + self.compute_max_size_in(value, specialize, path_names)?;

                Some(prefix + u64::from(max) * entry)
            }
            TypeRef::Nullable(inner) => {
                Some(BOOL + self.compute_max_size_in(inner, specialize, path_names)?)
            }
            TypeRef::Declaration(name) => {
                let declaration = self.schema.find_declaration(name)?;

                if !path_names.insert(name) {
                    return None;
                }

                let size = match &declaration.kind {
                    TypeKind::Struct { .. } => self.compute_struct_size_in(declaration, path_names),
                    TypeKind::Union(variants) => {
                        let mut max = 0;

                        for variant in variants {
                            let payload = match &variant.payload {
                                Payload::Unit => Some(0),
                                Payload::Value(ty) => {
                                    self.compute_max_size_in(ty, true, path_names)
                                }
                                Payload::Fields(fields) => {
                                    self.compute_fields_size(fields, path_names)
                                }
                            };

                            max = max.max(payload?);
                        }

                        let tag = TagWidth::for_count(variants.len()).byte_size() as u64;

                        Some(tag + max)
                    }
                    TypeKind::Enumeration(members) => {
                        Some(TagWidth::for_count(members.len()).byte_size() as u64)
                    }
                };

                path_names.remove(name.as_str());

                size
            }
        }
    }

    fn compute_fields_size<'d>(
        &'d self,
        fields: &'d [Field],
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        let mut expanded = Vec::new();

        self.expand_fields(fields, &mut expanded);

        self.compute_field_refs_size(&expanded, path_names)
    }

    fn compute_field_refs_size<'d>(
        &'d self,
        fields: &[&'d Field],
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        let mut size = Self::compute_flag_bytes(fields);

        for field in fields {
            size += self.compute_field_size(field, path_names)?;
        }

        Some(size)
    }

    fn compute_bounded_size_in<'d>(
        &'d self,
        fields: &'d [Field],
        path_names: &mut HashSet<&'d str>,
    ) -> u64 {
        let mut expanded = Vec::new();

        self.expand_fields(fields, &mut expanded);

        self.compute_bounded_field_refs(&expanded, path_names)
    }

    fn compute_bounded_field_refs<'d>(
        &'d self,
        fields: &[&'d Field],
        path_names: &mut HashSet<&'d str>,
    ) -> u64 {
        let flags = Self::compute_flag_bytes(fields);

        fields.iter().fold(flags, |size, field| {
            size + self.compute_field_size(field, path_names).unwrap_or(0)
        })
    }

    fn compute_field_size<'d>(
        &'d self,
        field: &'d Field,
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        let is_optional = field.optional || field.default.is_some();
        let is_nullable = field.ty.is_nullable();

        match field.ty.non_null() {
            TypeRef::Bool => Some(0),
            TypeRef::Number(kind, range)
                if !is_optional
                    && !is_nullable
                    && IntEncoding::sub_byte_range(*kind, range).is_some() =>
            {
                Some(0)
            }
            ty => self.compute_max_size_in(ty, true, path_names),
        }
    }

    fn compute_flag_bytes(fields: &[&Field]) -> u64 {
        let bits: u64 = fields
            .iter()
            .map(|field| {
                let is_optional = field.optional || field.default.is_some();
                let is_nullable = field.ty.is_nullable();

                if is_optional && is_nullable && matches!(field.ty.non_null(), TypeRef::Bool) {
                    return 2;
                }

                if !is_optional
                    && !is_nullable
                    && let TypeRef::Number(kind, range) = field.ty.non_null()
                    && let Some((_, _, bit_width)) = IntEncoding::sub_byte_range(*kind, range)
                {
                    return u64::from(bit_width);
                }

                u64::from(is_optional)
                    + u64::from(is_nullable)
                    + u64::from(matches!(field.ty.non_null(), TypeRef::Bool))
            })
            .sum();

        bits.div_ceil(FLAG_BITS)
    }

    fn measure_length_prefix(encoding: LengthEncoding, max: u32) -> u64 {
        match encoding {
            LengthEncoding::Exact(_) => 0,
            LengthEncoding::FixedU8 { .. } => 1,
            LengthEncoding::FixedU16 { .. } => 2,
            LengthEncoding::OffsetVaruint { min } => Self::measure_varuint(u64::from(max - min)),
            LengthEncoding::Varuint => Self::measure_varuint(u64::from(max)),
        }
    }

    fn measure_number(kind: NumberKind, range: &Range) -> u64 {
        match IntEncoding::resolve(kind, range) {
            IntEncoding::Constant(_) => 0,
            IntEncoding::FixedU8 { .. } | IntEncoding::FixedI8 => 1,
            IntEncoding::FixedU16 { .. } => 2,
            IntEncoding::Fixed32 | IntEncoding::F32 => 4,
            IntEncoding::Fixed64 | IntEncoding::F64 => 8,
            IntEncoding::UnsignedVarint { min } => {
                let max = Self::resolve_max_int(kind, range);
                let delta = u64::try_from(max - min).unwrap_or(u64::MAX);

                Self::measure_varuint(delta)
            }
            IntEncoding::NegatedVarint { max } => {
                let min = Self::resolve_min_int(kind, range);
                let delta = u64::try_from(max - min).unwrap_or(u64::MAX);

                Self::measure_varuint(delta)
            }
            IntEncoding::ZigzagVarint => match kind {
                NumberKind::U8 | NumberKind::I8 => 1,
                NumberKind::U16 | NumberKind::I16 => 3,
                NumberKind::U32 | NumberKind::I32 => 5,
                NumberKind::U64 | NumberKind::I64 => 9,
                NumberKind::F32 | NumberKind::Fixed32 => 4,
                NumberKind::F64 | NumberKind::Fixed64 => 8,
            },
        }
    }

    fn resolve_min_int(kind: NumberKind, range: &Range) -> i128 {
        if let Some(min) = range.min.as_deref().and_then(|s| s.parse::<i128>().ok()) {
            return min;
        }

        match kind {
            NumberKind::I8 => i128::from(i8::MIN),
            NumberKind::I16 => i128::from(i16::MIN),
            NumberKind::I32 => i128::from(i32::MIN),
            NumberKind::I64 => i128::from(i64::MIN),
            NumberKind::U8
            | NumberKind::U16
            | NumberKind::U32
            | NumberKind::U64
            | NumberKind::Fixed32
            | NumberKind::Fixed64
            | NumberKind::F32
            | NumberKind::F64 => 0,
        }
    }

    fn resolve_max_int(kind: NumberKind, range: &Range) -> i128 {
        if let Some(max) = range.max.as_deref().and_then(|s| s.parse::<i128>().ok()) {
            return max;
        }

        match kind {
            NumberKind::U8 => i128::from(u8::MAX),
            NumberKind::U16 => i128::from(u16::MAX),
            NumberKind::U32 => i128::from(u32::MAX),
            NumberKind::U64 => i128::from(u64::MAX),
            NumberKind::I8 => i128::from(i8::MAX),
            NumberKind::I16 => i128::from(i16::MAX),
            NumberKind::I32 => i128::from(i32::MAX),
            NumberKind::I64 => i128::from(i64::MAX),
            _ => 0,
        }
    }

    fn measure_varuint(value: u64) -> u64 {
        if value < (1 << 7) {
            1
        } else if value < (1 << 14) {
            2
        } else if value < (1 << 21) {
            3
        } else if value < (1 << 28) {
            4
        } else if value < (1 << 35) {
            5
        } else if value < (1 << 42) {
            6
        } else if value < (1 << 49) {
            7
        } else if value < (1 << 56) {
            8
        } else {
            9
        }
    }
}
