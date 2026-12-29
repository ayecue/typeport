use super::{BOOL, BYTES, CHAR, FLATTEN, LIST, MATCH, RECORD, STRING, SchemaParser};
use crate::error::DefinitionError;
use crate::model::{
    DocumentationRef, Field, Length, Literal, Member, NumberKind, Payload, Range, Span,
    StringEncoding, StringRequirements, TagList, TypeRef, Variant,
};
use crate::syntax::lexer::{Token, TokenKind};

/// A field up to its `:`, so an extension can parse the remainder.
pub struct FieldHead {
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    pub optional: bool,
    pub flatten: bool,
    pub span: Span,
}

impl SchemaParser {
    pub fn parse_fields(&mut self) -> Result<Vec<Field>, DefinitionError> {
        self.parse_field_list(|_, head| Ok(Some(head)))
    }

    /// `extension` parses an extension field and returns `None`, or returns the head of a schema field.
    pub fn parse_field_list(
        &mut self,
        mut extension: impl FnMut(&mut Self, FieldHead) -> Result<Option<FieldHead>, DefinitionError>,
    ) -> Result<Vec<Field>, DefinitionError> {
        self.expect('{')?;

        let mut fields = Vec::new();

        while !self.consume('}') {
            let docs = self.parse_docs();
            let tags = self.parse_tags()?;
            let span = self.peek().span;
            let flatten = self.is_flatten();

            if flatten {
                self.advance();
            }

            let name = self.parse_name()?;
            let optional = self.consume('?');

            self.expect(':')?;

            let head = FieldHead {
                docs,
                tags,
                name,
                optional,
                flatten,
                span,
            };

            if let Some(head) = extension(self, head)? {
                let ty = self.parse_type_ref()?;
                let default = if self.consume('=') {
                    Some(self.parse_literal()?)
                } else {
                    None
                };

                fields.push(Field {
                    id: self.allocate_field_id(),
                    docs: head.docs,
                    tags: head.tags,
                    name: head.name,
                    order: u32::try_from(fields.len()).expect("field order fits u32"),
                    previous_name: None,
                    optional: head.optional,
                    flatten: head.flatten,
                    ty,
                    default,
                    fill: None,
                    origin_minor: None,
                    span: head.span,
                });
            }

            if !self.consume(',') {
                self.expect('}')?;
                break;
            }
        }

        Ok(fields)
    }

    fn is_flatten(&self) -> bool {
        matches!(&self.peek().kind, TokenKind::Ident(keyword) if keyword == FLATTEN)
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::Ident(_),
                    ..
                })
            )
    }

    pub fn parse_variants(&mut self) -> Result<Vec<Variant>, DefinitionError> {
        self.expect('{')?;

        let mut variants = Vec::new();

        while !self.consume('}') {
            let docs = self.parse_docs();
            let tags = self.parse_tags()?;
            let span = self.peek().span;
            let name = self.parse_name()?;
            let payload = if self.consume('(') {
                let value = self.parse_type_ref()?;

                self.expect(')')?;

                Payload::Value(value)
            } else if self.is('{') {
                Payload::Fields(self.parse_fields()?)
            } else {
                Payload::Unit
            };

            variants.push(Variant {
                id: self.allocate_variant_id(),
                docs,
                tags,
                name,
                index: u32::try_from(variants.len()).expect("variant index fits u32"),
                previous_name: None,
                payload,
                origin_minor: None,
                span,
            });
            if !self.consume(',') {
                self.expect('}')?;
                break;
            }
        }

        Ok(variants)
    }

    pub fn parse_members(&mut self) -> Result<Vec<Member>, DefinitionError> {
        self.expect('{')?;

        let mut members = Vec::new();

        while !self.consume('}') {
            let docs = self.parse_docs();
            let tags = self.parse_tags()?;
            let span = self.peek().span;
            let name = self.parse_name()?;
            let value = if self.consume('=') {
                Some(self.parse_number()?)
            } else {
                None
            };

            members.push(Member {
                id: self.allocate_member_id(),
                docs,
                tags,
                name,
                previous_name: None,
                value,
                origin_minor: None,
                span,
            });
            if !self.consume(',') {
                self.expect('}')?;
                break;
            }
        }

        Ok(members)
    }

    pub fn parse_type_ref(&mut self) -> Result<TypeRef, DefinitionError> {
        let name = self.parse_name()?;
        let ty = match name.as_str() {
            BOOL => TypeRef::Bool,
            CHAR => TypeRef::Char,
            STRING => {
                let encoding = if self.consume('<') {
                    let span = self.peek().span;
                    let encoding = match self.parse_name()?.as_str() {
                        "utf8" => StringEncoding::Utf8,
                        "utf16le" => StringEncoding::Utf16Le,
                        _ => {
                            return Err(DefinitionError::new(span, "expected `utf8` or `utf16le`"));
                        }
                    };

                    self.expect('>')?;

                    encoding
                } else {
                    StringEncoding::Utf8
                };

                TypeRef::String(encoding, self.parse_string_requirements()?)
            }
            BYTES => TypeRef::Bytes(self.parse_length_requirement(Self::parse_size_bound)?),
            LIST => {
                let item = self.parse_type_argument()?;

                TypeRef::List(
                    Box::new(item),
                    self.parse_length_requirement(Self::parse_count_bound)?,
                )
            }
            RECORD => {
                self.expect('<')?;

                let first = self.parse_type_ref()?;
                let (key, value) = if self.consume(',') {
                    (first, self.parse_type_ref()?)
                } else {
                    (
                        TypeRef::String(StringEncoding::Utf8, StringRequirements::default()),
                        first,
                    )
                };

                self.expect('>')?;

                TypeRef::Record {
                    key: Box::new(key),
                    value: Box::new(value),
                    length: self.parse_length_requirement(Self::parse_count_bound)?,
                }
            }
            _ => match NumberKind::from_keyword(&name) {
                Some(kind) => TypeRef::Number(kind, self.parse_bounds()?),
                None => TypeRef::Declaration(self.parse_qualified_name(name)?),
            },
        };

        Ok(if self.consume('?') {
            TypeRef::Nullable(Box::new(ty))
        } else {
            ty
        })
    }

    pub fn parse_length_requirement(
        &mut self,
        bound: fn(&mut Self) -> Result<u32, DefinitionError>,
    ) -> Result<Length, DefinitionError> {
        if !self.consume('(') {
            return Ok(Length::ANY);
        }

        let length = self.parse_length(bound)?;

        self.expect(')')?;

        Ok(length)
    }

    fn parse_string_requirements(&mut self) -> Result<StringRequirements, DefinitionError> {
        let mut requirements = StringRequirements::default();

        if !self.consume('(') {
            return Ok(requirements);
        }

        let (mut has_length, mut has_pattern) = (false, false);

        loop {
            let span = self.peek().span;

            if self.consume_keyword(MATCH) {
                if std::mem::replace(&mut has_pattern, true) {
                    return Err(DefinitionError::new(
                        span,
                        "a string type can have only one `match`",
                    ));
                }

                requirements.pattern = Some(self.parse_text()?);
            } else {
                if std::mem::replace(&mut has_length, true) {
                    return Err(DefinitionError::new(
                        span,
                        "a string type can have only one length",
                    ));
                }

                requirements.length = self.parse_length(Self::parse_size_bound)?;
            }

            if !self.consume(',') {
                break;
            }
        }

        self.expect(')')?;

        Ok(requirements)
    }

    fn parse_length(
        &mut self,
        bound: fn(&mut Self) -> Result<u32, DefinitionError>,
    ) -> Result<Length, DefinitionError> {
        let (min, max) = self.parse_range(bound)?;

        Ok(Length {
            min: min.unwrap_or(0),
            max,
        })
    }

    fn parse_bounds(&mut self) -> Result<Range, DefinitionError> {
        if !self.consume('(') {
            return Ok(Range::default());
        }

        let (min, max) = self.parse_range(|parser| match parser.parse_number_literal()? {
            Literal::Number(digits) => Ok(digits),
            _ => unreachable!("a number literal is a number"),
        })?;

        self.expect(')')?;

        Ok(Range { min, max })
    }

    fn parse_range<T>(
        &mut self,
        bound: impl Fn(&mut Self) -> Result<T, DefinitionError>,
    ) -> Result<(Option<T>, Option<T>), DefinitionError> {
        let span = self.peek().span;
        let min = if self.is('.') {
            None
        } else {
            Some(bound(self)?)
        };

        self.expect('.')?;
        self.expect('.')?;
        if self.consume('=') {
            return Ok((min, Some(bound(self)?)));
        }

        if min.is_none() || !(self.is(')') || self.is(',')) {
            return Err(DefinitionError::new(
                span,
                "a range is `min..=max`, `..=max` or `min..`",
            ));
        }

        Ok((min, None))
    }

    pub fn parse_type_argument(&mut self) -> Result<TypeRef, DefinitionError> {
        self.expect('<')?;

        let ty = self.parse_type_ref()?;

        self.expect('>')?;

        Ok(ty)
    }
}
