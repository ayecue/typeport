use std::collections::BTreeMap;

use crate::model::{Field, FieldId, Member, MemberId, TypeOrigin, Variant, VariantId};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdditionTable {
    fields: Vec<u16>,
    variants: Vec<u16>,
    members: Vec<u16>,
    /// Minors before the first import repeat its minor, as they have none of its types.
    import_minors: BTreeMap<String, Vec<u16>>,
}

impl AdditionTable {
    pub const EMPTY: Self = Self {
        fields: Vec::new(),
        variants: Vec::new(),
        members: Vec::new(),
        import_minors: BTreeMap::new(),
    };

    /// For each minor of the definition from 0; the generated code encodes the schema's types at these minors.
    #[must_use]
    pub fn resolve_import_minors(&self, origin: &TypeOrigin) -> Vec<u16> {
        self.import_minors
            .get(&origin.schema)
            .cloned()
            .unwrap_or_else(|| vec![origin.version.minor])
    }

    pub fn set_import_minor(
        &mut self,
        name: &str,
        previous: &[u16],
        older: Option<u16>,
        minor: u16,
        import_minor: u16,
    ) {
        let mut minors = if previous.is_empty() {
            vec![older.unwrap_or(import_minor); usize::from(minor)]
        } else {
            previous.to_vec()
        };

        minors.resize(usize::from(minor), *minors.last().unwrap_or(&import_minor));
        minors.push(import_minor);
        self.import_minors.insert(name.to_owned(), minors);
    }

    pub fn find_import_minors(&self, name: &str) -> &[u16] {
        self.import_minors.get(name).map_or(&[], Vec::as_slice)
    }

    /// The minor of its schema for a field of an imported type, else of the definition.
    #[must_use]
    pub fn resolve_field_minor(&self, field: &Field) -> u16 {
        field
            .origin_minor
            .unwrap_or_else(|| Self::read_minor(&self.fields, field.id.index()))
    }

    #[must_use]
    pub fn resolve_variant_minor(&self, variant: &Variant) -> u16 {
        variant
            .origin_minor
            .unwrap_or_else(|| Self::read_minor(&self.variants, variant.id.index()))
    }

    #[must_use]
    pub fn resolve_member_minor(&self, member: &Member) -> u16 {
        member
            .origin_minor
            .unwrap_or_else(|| Self::read_minor(&self.members, member.id.index()))
    }

    pub fn set_field(&mut self, id: FieldId, minor: u16) {
        Self::write_minor(&mut self.fields, id.index(), minor);
    }

    pub fn set_variant(&mut self, id: VariantId, minor: u16) {
        Self::write_minor(&mut self.variants, id.index(), minor);
    }

    pub fn set_member(&mut self, id: MemberId, minor: u16) {
        Self::write_minor(&mut self.members, id.index(), minor);
    }

    fn read_minor(minors: &[u16], index: usize) -> u16 {
        minors.get(index).copied().unwrap_or(0)
    }

    fn write_minor(minors: &mut Vec<u16>, index: usize, minor: u16) {
        if minors.len() <= index {
            minors.resize(index + 1, 0);
        }

        minors[index] = minor;
    }
}
