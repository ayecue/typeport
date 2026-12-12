use typedef_schema_definition::{DocumentationRef, Schema, TagList, TypeRef};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MajorFooter {
    pub ordinary_tag_declarations: Vec<OrdinaryTagDeclaration>,
    pub items: Vec<ItemMetadata>,
    pub extension: Vec<u8>,
    /// FNV-1a of the model bytes after normalizing CRLF to LF; not part of a record lock.
    pub model_hash: u32,
}

impl MajorFooter {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ordinary_tag_declarations.is_empty()
            && self.items.is_empty()
            && self.extension.is_empty()
            && self.model_hash == 0
    }

    /// FNV-1a over the source bytes, ignoring each carriage return immediately followed by a line feed.
    #[must_use]
    pub fn hash_model_source(source: &[u8]) -> u32 {
        let mut bytes = source.iter().peekable();
        let mut hash = 2_166_136_261_u32;

        while let Some(byte) = bytes.next() {
            if *byte == b'\r' && bytes.peek() == Some(&&b'\n') {
                continue;
            }

            hash = (hash ^ u32::from(*byte)).wrapping_mul(16_777_619);
        }

        hash
    }

    /// Records an item's documentation and its ordinary tags, those `schema` doesn't declare `const`.
    pub fn push_item(
        &mut self,
        schema: &Schema,
        path: &str,
        docs: &DocumentationRef,
        tags: &TagList,
    ) {
        let ordinary_tags: Vec<_> = tags
            .tags()
            .iter()
            .filter(|tag| {
                schema
                    .find_tag_declaration(&tag.name)
                    .is_some_and(|declaration| !declaration.is_const)
            })
            .map(|tag| OrdinaryTag {
                name: tag.name.clone(),
                value: tag.value.clone(),
            })
            .collect();

        self.items.push(ItemMetadata {
            path: path.to_owned(),
            docs: docs.lines().to_vec(),
            ordinary_tags,
        });
    }

    pub(crate) fn find_item_order(&self, path: &str) -> usize {
        self.items
            .iter()
            .position(|item| item.path == path)
            .unwrap_or(usize::MAX)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrdinaryTagDeclaration {
    pub docs: Vec<String>,
    pub name: String,
    pub ty: Option<TypeRef>,
    pub places: Vec<String>,
    pub repeatable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemMetadata {
    pub path: String,
    pub docs: Vec<String>,
    pub ordinary_tags: Vec<OrdinaryTag>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrdinaryTag {
    pub name: String,
    pub value: Option<typedef_schema_definition::Literal>,
}
