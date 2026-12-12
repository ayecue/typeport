use logos::{FilterResult, Logos};

use super::lines::LineIndex;
use crate::error::DefinitionError;
use crate::model::Span;

const DOC_COMMENT: &str = "///";

#[derive(Logos, Debug, Clone, PartialEq, Eq)]
#[logos(error = LexError, skip r"\s+", skip(r"//[^\n]*", allow_greedy = true))]
pub enum TokenKind {
    #[regex(r"[A-Za-z_][A-Za-z0-9_]*", |lexer| lexer.slice().to_owned())]
    Ident(String),
    #[token("\"", Lexer::lex_string)]
    Text(String),
    /// Digits with an optional unit, such as `64KiB`.
    #[regex(r"[0-9][A-Za-z0-9]*", |lexer| lexer.slice().to_owned())]
    Number(String),
    /// A `///` line; `////` starts a plain comment.
    #[regex(r"///[^\n]*", Lexer::lex_doc_comment, allow_greedy = true)]
    Doc(String),
    #[regex(r"[{}()\[\]<>,:?=;.\-@]", |lexer| lexer.slice().chars().next())]
    Punct(char),
    #[token("->")]
    Arrow,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LexError {
    #[default]
    UnexpectedCharacter,
    InvalidEscape,
    UnclosedString,
}

pub(crate) struct Lexer<'a> {
    source: &'a str,
    lines: LineIndex<'a>,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            lines: LineIndex::new(source),
        }
    }

    pub(crate) fn tokenize(self) -> Result<Vec<Token>, DefinitionError> {
        let mut lexer = TokenKind::lexer(self.source);
        let mut tokens = Vec::new();

        while let Some(kind) = lexer.next() {
            let start = lexer.span().start;
            let span = self.lines.locate(start);
            let kind = kind.map_err(|error| {
                let message = match error {
                    LexError::UnexpectedCharacter => {
                        let char = self.source[start..].chars().next().unwrap_or_default();

                        format!("unexpected character `{char}`")
                    }
                    LexError::InvalidEscape => {
                        "only `\\\"` and `\\\\` are valid escapes in a string".to_owned()
                    }
                    LexError::UnclosedString => "unclosed string".to_owned(),
                };

                DefinitionError::new(span, message)
            })?;

            tokens.push(Token { kind, span });
        }

        tokens.push(Token {
            kind: TokenKind::End,
            span: self.lines.locate(self.source.len()),
        });

        Ok(tokens)
    }

    fn lex_doc_comment(lexer: &logos::Lexer<'_, TokenKind>) -> FilterResult<String, LexError> {
        let text = &lexer.slice()[DOC_COMMENT.len()..];

        if text.starts_with('/') {
            return FilterResult::Skip;
        }

        FilterResult::Emit(text.strip_prefix(' ').unwrap_or(text).trim_end().to_owned())
    }

    /// After the opening quote; the closing quote must be on the same line.
    fn lex_string(lexer: &mut logos::Lexer<'_, TokenKind>) -> Result<String, LexError> {
        let mut text = String::new();
        let mut chars = lexer.remainder().char_indices();

        while let Some((offset, char)) = chars.next() {
            match char {
                '"' => {
                    lexer.bump(offset + 1);

                    return Ok(text);
                }
                '\\' => match chars.next() {
                    Some((_, character @ ('"' | '\\'))) => text.push(character),
                    _ => return Err(LexError::InvalidEscape),
                },
                '\n' => return Err(LexError::UnclosedString),
                char => text.push(char),
            }
        }

        Err(LexError::UnclosedString)
    }
}
