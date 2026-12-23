use super::{
    DocumentationRef, Literal, Span, StringEncoding, StringRequirements, TypeOrigin, TypeRef,
};
use crate::version::Version;

pub const TYPEDEF_SCHEMA: &str = "typedef";
pub const TYPEDEF_VERSION: Version = Version::new(1, 0);

pub const OVERLAY_TAG: &str = "overlay";

pub const KEBAB_CASE_TAG: &str = "kebab_case";
pub const LOWER_CASE_TAG: &str = "lower_case";

pub const JSON_NAME_TAG: &str = "json_name";

/// Tags do not affect binary layout or fingerprints.
#[derive(Debug, Clone, PartialEq)]
pub struct TagDeclaration {
    pub docs: DocumentationRef,
    pub name: String,
    /// `None` for a flag.
    pub ty: Option<TypeRef>,
    pub places: Vec<TagPlace>,
    pub repeatable: bool,
    /// A `const tag`: a version records its values, and changing them on a released item requires a new major.
    pub is_const: bool,
    /// typedef's origin for the tags `use typedef 1.0;` declares.
    pub origin: Option<TypeOrigin>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagPlace {
    /// A field of a struct, a union variant or a language built on the schema language.
    Field,
    Struct,
    Union,
    Variant,
    Enumeration,
    Member,
    Extension(ExtensionPlace),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtensionPlace(pub &'static str);

impl TagPlace {
    pub const SCHEMA: [Self; 6] = [
        Self::Field,
        Self::Struct,
        Self::Union,
        Self::Variant,
        Self::Enumeration,
        Self::Member,
    ];

    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Field => "field",
            Self::Struct => "struct",
            Self::Union => "union",
            Self::Variant => "variant",
            Self::Enumeration => "enum",
            Self::Member => "member",
            Self::Extension(ExtensionPlace(keyword)) => keyword,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub name: String,
    pub value: Option<Literal>,
    pub span: Span,
}

/// In declaration order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagList(Vec<Tag>);

impl TagList {
    #[must_use]
    pub fn from_tags(tags: Vec<Tag>) -> Self {
        Self(tags)
    }

    pub fn push(&mut self, tag: Tag) {
        self.0.push(tag);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn tags(&self) -> &[Tag] {
        &self.0
    }

    /// Only `repeated` declarations permit multiple matches.
    pub fn find_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Tag> {
        self.0.iter().filter(move |tag| tag.name == name)
    }

    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.find_all(name).next().is_some()
    }
}

impl TagDeclaration {
    pub(crate) fn create_typedef_tags(span: Span) -> [Self; 4] {
        let origin = Some(TypeOrigin {
            schema: TYPEDEF_SCHEMA.to_owned(),
            version: TYPEDEF_VERSION,
        });

        [
            Self {
                docs: DocumentationRef::default(),
                name: OVERLAY_TAG.to_owned(),
                ty: None,
                places: vec![TagPlace::Field, TagPlace::Struct],
                repeatable: false,
                is_const: true,
                origin: origin.clone(),
                span,
            },
            Self {
                docs: DocumentationRef::default(),
                name: KEBAB_CASE_TAG.to_owned(),
                ty: None,
                places: vec![TagPlace::Enumeration, TagPlace::Union],
                repeatable: false,
                is_const: true,
                origin: origin.clone(),
                span,
            },
            Self {
                docs: DocumentationRef::default(),
                name: LOWER_CASE_TAG.to_owned(),
                ty: None,
                places: vec![TagPlace::Enumeration, TagPlace::Union],
                repeatable: false,
                is_const: true,
                origin: origin.clone(),
                span,
            },
            Self {
                docs: DocumentationRef::default(),
                name: JSON_NAME_TAG.to_owned(),
                ty: Some(TypeRef::String(
                    StringEncoding::Utf8,
                    StringRequirements::default(),
                )),
                places: vec![TagPlace::Field, TagPlace::Member, TagPlace::Variant],
                repeatable: false,
                is_const: true,
                origin: origin.clone(),
                span,
            },
        ]
    }
}
