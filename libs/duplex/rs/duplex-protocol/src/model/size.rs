use std::collections::HashSet;

use typedef_schema::{Field, NumberKind, Payload, TypeDeclaration, TypeKind, TypeRef};

use super::Definition;

const BOOL: u64 = 1;
const CHAR: u64 = 3;
const FLAG_BITS: u64 = 8;
const VARUINT_BITS: u32 = 7;

impl Definition {
    #[must_use]
    pub fn compute_max_size(&self, ty: &TypeRef) -> Option<u64> {
        self.compute_max_size_in(ty, &mut HashSet::new())
    }

    #[must_use]
    pub fn compute_bounded_size(&self, fields: &[Field]) -> u64 {
        self.compute_bounded_size_in(fields, &mut HashSet::new())
    }

    #[must_use]
    pub fn compute_bounded_struct_size(&self, declaration: &TypeDeclaration) -> u64 {
        let TypeKind::Struct { fields, .. } = &declaration.kind else {
            return 0;
        };
        let parent_size = self
            .schema
            .find_parent(declaration)
            .map_or(0, |parent| self.compute_bounded_struct_size(parent));

        parent_size + self.compute_bounded_size(fields)
    }

    fn compute_struct_size_in<'d>(
        &'d self,
        declaration: &'d TypeDeclaration,
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        let TypeKind::Struct { fields, .. } = &declaration.kind else {
            return Some(0);
        };
        let parent_size = match self.schema.find_parent(declaration) {
            Some(parent) => self.compute_struct_size_in(parent, path_names)?,
            None => 0,
        };

        Some(parent_size + self.compute_fields_size(fields, path_names)?)
    }

    fn compute_max_size_in<'d>(
        &'d self,
        ty: &'d TypeRef,
        path_names: &mut HashSet<&'d str>,
    ) -> Option<u64> {
        match ty {
            TypeRef::Bool => Some(BOOL),
            TypeRef::Char => Some(CHAR),
            TypeRef::String(encoding, requirements) => {
                let max = u64::from(requirements.length.max?);
                // ASCII is the worst case: two UTF-16 bytes per UTF-8 byte.
                let bytes = match encoding {
                    typedef_schema::StringEncoding::Utf8 => max,
                    typedef_schema::StringEncoding::Utf16Le => max * 2,
                };

                Some(Self::measure_varuint(bytes) + bytes)
            }
            TypeRef::Bytes(length) => length.max.map(Self::measure_prefixed_length),
            TypeRef::Number(kind, _) => Some(Self::measure_number(*kind)),
            TypeRef::List(item, length) => {
                let max = length.max?;
                let item = self.compute_max_size_in(item, path_names)?;

                Some(Self::measure_varuint(u64::from(max)) + u64::from(max) * item)
            }
            TypeRef::Record { key, value, length } => {
                let max = length.max?;
                let entry = self.compute_max_size_in(key, path_names)?
                    + self.compute_max_size_in(value, path_names)?;

                Some(Self::measure_varuint(u64::from(max)) + u64::from(max) * entry)
            }
            TypeRef::Nullable(inner) => Some(BOOL + self.compute_max_size_in(inner, path_names)?),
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
                                Payload::Value(ty) => self.compute_max_size_in(ty, path_names),
                                Payload::Fields(fields) => {
                                    self.compute_fields_size(fields, path_names)
                                }
                            };

                            max = max.max(payload?);
                        }

                        Some(Self::measure_varuint(variants.len() as u64) + max)
                    }
                    TypeKind::Enumeration(members) => {
                        let max = members
                            .iter()
                            .enumerate()
                            .map(|(index, member)| {
                                member.value.unwrap_or(
                                    u32::try_from(index).expect("members are fewer than 2^32"),
                                )
                            })
                            .max()
                            .unwrap_or(0);

                        Some(Self::measure_varuint(u64::from(max)))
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
        match field.ty.non_null() {
            TypeRef::Bool => Some(0),
            ty => self.compute_max_size_in(ty, path_names),
        }
    }

    fn compute_flag_bytes(fields: &[Field]) -> u64 {
        let bits: u64 = fields
            .iter()
            .map(|field| {
                u64::from(field.optional || field.default.is_some())
                    + u64::from(field.ty.is_nullable())
                    + u64::from(matches!(field.ty.non_null(), TypeRef::Bool))
            })
            .sum();

        bits.div_ceil(FLAG_BITS)
    }

    fn measure_prefixed_length(length: u32) -> u64 {
        Self::measure_varuint(u64::from(length)) + u64::from(length)
    }

    fn measure_number(kind: NumberKind) -> u64 {
        match kind {
            NumberKind::U8 | NumberKind::I8 => 1,
            NumberKind::U16 | NumberKind::I16 => 3,
            NumberKind::U32 | NumberKind::I32 => 5,
            NumberKind::U64 | NumberKind::I64 => 10,
            NumberKind::F32 | NumberKind::Fixed32 => 4,
            NumberKind::F64 | NumberKind::Fixed64 => 8,
        }
    }

    fn measure_varuint(value: u64) -> u64 {
        u64::from(
            (u64::BITS - value.leading_zeros())
                .div_ceil(VARUINT_BITS)
                .max(1),
        )
    }
}
