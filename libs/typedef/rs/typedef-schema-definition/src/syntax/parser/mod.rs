mod literals;
mod types;

pub use types::FieldHead;

use super::lexer::{Lexer, Token, TokenKind};
use crate::check::NameCase;
use crate::error::DefinitionError;
use crate::imports::ImportResolver;
use crate::model::{
    Constant, DocumentationRef, ExtensionPlace, FieldId, Import, ImportRequirement, Literal,
    MemberId, Schema, SchemaBuilder, Span, TYPEDEF_SCHEMA, TYPEDEF_VERSION, Tag, TagDeclaration,
    TagList, TagPlace, TypeDeclaration, TypeKind, VariantId,
};
use crate::version::Version;

pub(super) const STRUCT: &str = "struct";
pub(super) const UNION: &str = "union";
pub(super) const ENUM: &str = "enum";
pub(super) const FLATTEN: &str = "flatten";
pub(super) const EXTENDS: &str = "extends";
pub(super) const USE: &str = "use";
pub(super) const AS: &str = "as";
pub(super) const CONST: &str = "const";
pub(super) const TAG: &str = "tag";
pub(super) const ON: &str = "on";
pub(super) const REPEATABLE: &str = "repeated";
pub(super) const MATCH: &str = "match";
pub(super) const TRUE: &str = "true";
pub(super) const FALSE: &str = "false";
pub(super) const NULL: &str = "null";
pub(super) const BOOL: &str = "bool";
pub(super) const CHAR: &str = "char";
pub(super) const STRING: &str = "string";
pub(super) const BYTES: &str = "bytes";
pub(super) const LIST: &str = "list";
pub(super) const RECORD: &str = "record";

/// Extensions parse the items the schema language has no keyword for, using the parser's token methods.
pub struct SchemaParser {
    tokens: Vec<Token>,
    position: usize,
    extension_places: &'static [ExtensionPlace],
    builder: SchemaBuilder,
}

impl SchemaParser {
    pub fn new(
        source: &str,
        extension_places: &'static [ExtensionPlace],
    ) -> Result<Self, DefinitionError> {
        Ok(Self {
            tokens: Lexer::new(source).tokenize()?,
            position: 0,
            extension_places,
            builder: SchemaBuilder::default(),
        })
    }

    pub(crate) fn parse<R: ImportResolver>(
        mut self,
        resolver: &mut R,
    ) -> Result<Schema, DefinitionError> {
        loop {
            let docs = self.parse_docs();
            let tags = self.parse_tags()?;

            if self.peek().kind == TokenKind::End && docs.is_empty() && tags.is_empty() {
                self.link_imports(resolver)?;

                return Ok(self.builder.schema);
            }

            if self.is_keyword(USE) && docs.is_empty() && tags.is_empty() {
                self.parse_use()?;
                continue;
            }

            if !self.parse_item(docs, tags)? {
                return Err(
                    self.create_token_error("`use`, `const`, `tag`, `struct`, `union` or `enum`")
                );
            }
        }
    }

    #[must_use]
    pub fn into_schema(self) -> Schema {
        self.builder.schema
    }

    /// Returns false, consuming nothing, for a token that starts no schema item.
    pub fn parse_item(
        &mut self,
        docs: DocumentationRef,
        tags: TagList,
    ) -> Result<bool, DefinitionError> {
        let token = self.peek().clone();
        let TokenKind::Ident(keyword) = &token.kind else {
            return Ok(false);
        };

        if [CONST, TAG].contains(&keyword.as_str()) && !tags.is_empty() {
            return Err(DefinitionError::new(
                token.span,
                format!("a `{keyword}` can't have tags"),
            ));
        }

        match keyword.as_str() {
            TAG => {
                self.advance();

                let declaration = self.parse_tag_declaration(docs, token.span, false)?;

                self.builder.schema.push_tag(declaration);
            }
            CONST => {
                self.advance();
                if self.consume_keyword(TAG) {
                    let declaration = self.parse_tag_declaration(docs, token.span, true)?;

                    self.builder.schema.push_tag(declaration);

                    return Ok(true);
                }

                let name = self.parse_name()?;

                self.expect(':')?;

                let ty = self.parse_type_ref()?;

                self.expect('=')?;

                let value = self.parse_literal()?;

                self.expect(';')?;
                self.builder.schema.push_constant(Constant {
                    docs,
                    name,
                    ty,
                    value,
                    origin: None,
                    span: token.span,
                });
            }
            STRUCT | UNION | ENUM => {
                self.advance();

                let name = self.parse_name()?;
                let kind = match keyword.as_str() {
                    STRUCT => {
                        let parent = if self.consume_keyword(EXTENDS) {
                            let name = self.parse_name()?;

                            Some(self.parse_qualified_name(name)?)
                        } else {
                            None
                        };

                        TypeKind::Struct {
                            parent,
                            fields: self.parse_fields()?,
                        }
                    }
                    UNION => TypeKind::Union(self.parse_variants()?),
                    _ => TypeKind::Enumeration(self.parse_members()?),
                };

                self.builder.schema.push_type(TypeDeclaration {
                    docs,
                    tags,
                    name,
                    previous_name: None,
                    kind,
                    overlay: None,
                    origin: None,
                    span: token.span,
                });
            }
            _ => return Ok(false),
        }

        Ok(true)
    }

    pub fn parse_use(&mut self) -> Result<(), DefinitionError> {
        let span = self.peek().span;

        self.advance();

        let name = self.parse_name()?;
        let requirement = self.parse_import_requirement()?;

        if name == TYPEDEF_SCHEMA {
            if !requirement.accepts(TYPEDEF_VERSION) {
                return Err(DefinitionError::new(
                    span,
                    format!(
                        "`use {TYPEDEF_SCHEMA}` requires version {TYPEDEF_VERSION}, which declares typedef's generator tags"
                    ),
                ));
            }

            self.expect(';')?;
            self.builder.schema.uses_typedef = true;
            for declaration in TagDeclaration::create_typedef_tags(span) {
                self.builder.schema.push_tag(declaration);
            }

            return Ok(());
        }

        let alias = if self.consume_keyword(AS) {
            let alias = self.parse_name()?;

            if !NameCase::Snake.matches(&alias) {
                return Err(DefinitionError::new(
                    span,
                    format!("the alias `{alias}` must be snake_case"),
                ));
            }

            Some(alias)
        } else {
            None
        };

        self.expect(';')?;
        if self
            .builder
            .schema
            .imports
            .iter()
            .any(|import| import.name == name)
        {
            return Err(DefinitionError::new(
                span,
                format!("`{name}` is already imported; a file imports one version of a schema"),
            ));
        }

        self.builder.schema.imports.push(Import {
            name,
            requirement,
            version: Version::default(),
            alias,
            span,
        });

        Ok(())
    }

    fn parse_import_requirement(&mut self) -> Result<ImportRequirement, DefinitionError> {
        if !matches!(self.peek().kind, TokenKind::Number(_)) {
            return Ok(ImportRequirement::Newest);
        }

        if matches!(self.peek_next().kind, TokenKind::Punct('.')) {
            return Ok(ImportRequirement::Exact(self.parse_version()?));
        }

        let span = self.peek().span;
        let major = u16::try_from(self.parse_number()?).map_err(|_| {
            DefinitionError::new(span, "a version's major number must be at most 65,535")
        })?;

        Ok(ImportRequirement::Major(major))
    }

    pub fn parse_version(&mut self) -> Result<Version, DefinitionError> {
        let span = self.peek().span;
        let major = self.parse_number()?;

        self.expect('.')?;

        let minor = self.parse_number()?;
        let part = |number: u32| {
            u16::try_from(number).map_err(|_| {
                DefinitionError::new(
                    span,
                    "a version's major and minor numbers must be at most 65,535",
                )
            })
        };

        Ok(Version::new(part(major)?, part(minor)?))
    }

    /// Imported fields, variants and members continue the IDs of the parsed ones.
    pub fn link_imports<R: ImportResolver>(
        &mut self,
        resolver: &mut R,
    ) -> Result<(), DefinitionError> {
        self.builder.link_imports(resolver)
    }

    pub(crate) fn allocate_field_id(&mut self) -> FieldId {
        self.builder.allocate_field_id()
    }

    pub(crate) fn allocate_variant_id(&mut self) -> VariantId {
        self.builder.allocate_variant_id()
    }

    pub(crate) fn allocate_member_id(&mut self) -> MemberId {
        self.builder.allocate_member_id()
    }

    fn parse_tag_declaration(
        &mut self,
        docs: DocumentationRef,
        span: Span,
        is_const: bool,
    ) -> Result<TagDeclaration, DefinitionError> {
        let name = self.parse_name()?;
        let ty = if self.consume(':') {
            Some(self.parse_type_ref()?)
        } else {
            None
        };

        if !self.consume_keyword(ON) {
            return Err(self.create_token_error("`:` or `on`"));
        }

        let mut places = Vec::new();

        loop {
            let place_span = self.peek().span;
            let keyword = self.parse_name()?;
            let Some(place) = self.resolve_tag_place(&keyword) else {
                let keywords: Vec<String> = self
                    .places()
                    .map(|place| format!("`{}`", place.keyword()))
                    .collect();

                return Err(DefinitionError::new(
                    place_span,
                    format!(
                        "`{keyword}` isn't a place for tags; use one of {}",
                        keywords.join(", ")
                    ),
                ));
            };

            if places.contains(&place) {
                return Err(DefinitionError::new(
                    place_span,
                    format!("the tag `{name}` lists `{keyword}` twice"),
                ));
            }

            places.push(place);
            if !self.consume(',') {
                break;
            }
        }

        let repeatable = self.consume_keyword(REPEATABLE);

        self.expect(';')?;

        Ok(TagDeclaration {
            docs,
            name,
            ty,
            places,
            repeatable,
            is_const,
            origin: None,
            span,
        })
    }

    fn places(&self) -> impl Iterator<Item = TagPlace> {
        self.extension_places
            .iter()
            .map(|place| TagPlace::Extension(*place))
            .chain(TagPlace::SCHEMA)
    }

    fn resolve_tag_place(&self, keyword: &str) -> Option<TagPlace> {
        self.places().find(|place| place.keyword() == keyword)
    }

    pub fn parse_tags(&mut self) -> Result<TagList, DefinitionError> {
        let mut tags = TagList::default();

        while self.is('@') {
            let span = self.peek().span;

            self.advance();

            let name = self.parse_name()?;
            let value = if self.consume('(') {
                let value = if self.has_named_argument() {
                    self.parse_named_arguments()?
                } else {
                    let value = self.parse_literal()?;

                    self.expect(')')?;

                    value
                };

                Some(value)
            } else {
                None
            };

            tags.push(Tag { name, value, span });
        }

        Ok(tags)
    }

    fn has_named_argument(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Ident(_))
            && matches!(self.peek_next().kind, TokenKind::Punct('='))
    }

    fn parse_named_arguments(&mut self) -> Result<Literal, DefinitionError> {
        let mut entries = Vec::new();

        loop {
            let field = self.parse_name()?;

            self.expect('=')?;
            entries.push((Literal::Name(field), self.parse_literal()?));

            if !self.consume(',') {
                self.expect(')')?;

                return Ok(Literal::Map(entries));
            }

            if self.consume(')') {
                return Ok(Literal::Map(entries));
            }
        }
    }

    pub fn parse_docs(&mut self) -> DocumentationRef {
        let mut docs = DocumentationRef::default();

        while let TokenKind::Doc(line) = &self.peek().kind {
            docs.push(line.clone());
            self.advance();
        }

        docs
    }

    pub fn parse_name(&mut self) -> Result<String, DefinitionError> {
        match &self.peek().kind {
            TokenKind::Ident(name) => {
                let name = name.clone();

                self.advance();

                Ok(name)
            }
            _ => Err(self.create_token_error("a name")),
        }
    }

    fn parse_qualified_name(&mut self, prefix: String) -> Result<String, DefinitionError> {
        if !self.consume('.') {
            return Ok(prefix);
        }

        Ok(format!("{prefix}.{}", self.parse_name()?))
    }

    fn has_qualifier(&self) -> bool {
        matches!(
            self.tokens.get(self.position + 1..self.position + 3),
            Some([
                Token {
                    kind: TokenKind::Punct('.'),
                    ..
                },
                Token {
                    kind: TokenKind::Ident(_),
                    ..
                }
            ])
        )
    }

    pub fn parse_text(&mut self) -> Result<String, DefinitionError> {
        match &self.peek().kind {
            TokenKind::Text(text) => {
                let text = text.clone();

                self.advance();

                Ok(text)
            }
            _ => Err(self.create_token_error("a text in quotes")),
        }
    }

    pub fn is_keyword(&self, keyword: &str) -> bool {
        matches!(&self.peek().kind, TokenKind::Ident(ident) if ident == keyword)
    }

    pub fn consume_keyword(&mut self, keyword: &str) -> bool {
        let present = self.is_keyword(keyword);

        if present {
            self.advance();
        }

        present
    }

    pub fn expect(&mut self, punct: char) -> Result<(), DefinitionError> {
        if self.consume(punct) {
            Ok(())
        } else {
            Err(self.create_token_error(&format!("`{punct}`")))
        }
    }

    pub fn is(&self, punct: char) -> bool {
        self.peek().kind == TokenKind::Punct(punct)
    }

    pub fn consume(&mut self, punct: char) -> bool {
        let present = self.is(punct);

        if present {
            self.advance();
        }

        present
    }

    pub fn peek(&self) -> &Token {
        &self.tokens[self.position.min(self.tokens.len() - 1)]
    }

    pub fn peek_next(&self) -> &Token {
        &self.tokens[(self.position + 1).min(self.tokens.len() - 1)]
    }

    pub fn advance(&mut self) {
        self.position += 1;
    }

    pub fn create_token_error(&self, expectation: &str) -> DefinitionError {
        let token = self.peek();
        let actual = match &token.kind {
            TokenKind::Ident(name) => format!("`{name}`"),
            TokenKind::Text(text) => format!("\"{text}\""),
            TokenKind::Number(digits) => format!("`{digits}`"),
            TokenKind::Doc(_) => "a doc comment".to_owned(),
            TokenKind::Punct(punct) => format!("`{punct}`"),
            TokenKind::Arrow => "`->`".to_owned(),
            TokenKind::End => "the end of the file".to_owned(),
        };

        DefinitionError::new(
            token.span,
            format!("expected {expectation}, found {actual}"),
        )
    }
}
