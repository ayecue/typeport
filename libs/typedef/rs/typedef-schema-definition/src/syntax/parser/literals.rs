use super::{FALSE, NULL, SchemaParser, TRUE};
use crate::error::DefinitionError;
use crate::model::Literal;
use crate::syntax::lexer::{Token, TokenKind};

const SIZE_UNITS: &[(&str, u64)] = &[
    ("B", 1),
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
];

impl Literal {
    pub fn parse(source: &str) -> Result<Self, DefinitionError> {
        let mut parser = SchemaParser::new(source, &[])?;
        let literal = parser.parse_literal()?;

        if parser.peek().kind != TokenKind::End {
            return Err(parser.create_token_error("the end of the value"));
        }

        Ok(literal)
    }
}

impl SchemaParser {
    pub fn parse_literal(&mut self) -> Result<Literal, DefinitionError> {
        if self.consume('[') {
            return self.parse_list_literal();
        }

        if self.consume('{') {
            return self.parse_map_literal();
        }

        let literal = match &self.peek().kind {
            TokenKind::Ident(word) if self.has_qualifier() => {
                let word = word.clone();

                self.advance();

                return Ok(Literal::Name(self.parse_qualified_name(word)?));
            }
            TokenKind::Ident(word) => Literal::from_word(word),
            TokenKind::Text(text) => Literal::Text(text.clone()),
            TokenKind::Number(_) | TokenKind::Punct('-') => return self.parse_number_literal(),
            _ => return Err(self.create_token_error("a value")),
        };

        self.advance();

        Ok(literal)
    }

    fn parse_list_literal(&mut self) -> Result<Literal, DefinitionError> {
        let mut items = Vec::new();

        while !self.consume(']') {
            items.push(self.parse_literal()?);
            if !self.consume(',') {
                self.expect(']')?;
                break;
            }
        }

        Ok(Literal::List(items))
    }

    fn parse_map_literal(&mut self) -> Result<Literal, DefinitionError> {
        let mut entries = Vec::new();

        while !self.consume('}') {
            let key = self.parse_literal()?;

            self.expect(':')?;
            entries.push((key, self.parse_literal()?));
            if !self.consume(',') {
                self.expect('}')?;
                break;
            }
        }

        Ok(Literal::Map(entries))
    }

    pub(super) fn parse_number_literal(&mut self) -> Result<Literal, DefinitionError> {
        let mut number = String::new();

        if self.consume('-') {
            number.push('-');
        }

        number.push_str(&self.parse_digits()?);
        if self.is('.')
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::Number(_),
                    ..
                })
            )
        {
            self.advance();
            number.push('.');
            number.push_str(&self.parse_digits()?);
        }

        Ok(Literal::Number(number))
    }

    pub(super) fn parse_digits(&mut self) -> Result<String, DefinitionError> {
        match &self.peek().kind {
            TokenKind::Number(digits) => {
                let digits = digits.clone();

                self.advance();

                Ok(digits)
            }
            _ => Err(self.create_token_error("digits")),
        }
    }

    pub fn parse_size(&mut self) -> Result<u32, DefinitionError> {
        self.parse_number_with_unit(SIZE_UNITS, "a size", 1)
    }

    pub fn parse_size_bound(&mut self) -> Result<u32, DefinitionError> {
        self.parse_number_with_unit(SIZE_UNITS, "a size", 0)
    }

    pub fn parse_count_bound(&mut self) -> Result<u32, DefinitionError> {
        self.parse_number_with_unit(&[], "a count", 0)
    }

    pub fn parse_number_with_unit(
        &mut self,
        units: &[(&str, u64)],
        quantity: &str,
        minimum: u32,
    ) -> Result<u32, DefinitionError> {
        let TokenKind::Number(token) = &self.peek().kind else {
            return Err(self.create_token_error(quantity));
        };
        let span = self.peek().span;
        let unit_offset = token
            .find(|char: char| !char.is_ascii_digit())
            .unwrap_or(token.len());
        let (digits, unit) = token.split_at(unit_offset);
        let scale = if unit.is_empty() {
            1
        } else if units.is_empty() {
            return Err(DefinitionError::new(
                span,
                format!("{quantity} accepts no unit: `{token}`"),
            ));
        } else {
            let names: Vec<&str> = units.iter().map(|(name, _)| *name).collect();

            units
                .iter()
                .find(|(name, _)| *name == unit)
                .map(|(_, scale)| *scale)
                .ok_or_else(|| {
                    DefinitionError::new(
                        span,
                        format!(
                            "`{unit}` isn't a unit of {quantity}; use `{}`",
                            names.join("`, `")
                        ),
                    )
                })?
        };
        let value = digits
            .parse::<u64>()
            .ok()
            .and_then(|digits| digits.checked_mul(scale))
            .and_then(|value| u32::try_from(value).ok())
            .filter(|&value| value >= minimum)
            .ok_or_else(|| {
                DefinitionError::new(
                    span,
                    format!("`{token}` is out of range; {quantity} must be between {minimum} and 4,294,967,295"),
                )
            })?;

        self.advance();

        Ok(value)
    }

    pub fn parse_number(&mut self) -> Result<u32, DefinitionError> {
        match &self.peek().kind {
            TokenKind::Number(digits) => {
                let span = self.peek().span;
                let value = digits.parse().map_err(|_| {
                    DefinitionError::new(
                        span,
                        format!("`{digits}` is too large; the maximum is 4,294,967,295"),
                    )
                })?;

                self.advance();

                Ok(value)
            }
            _ => Err(self.create_token_error("a number")),
        }
    }
}

impl Literal {
    fn from_word(word: &str) -> Self {
        match word {
            TRUE => Self::Bool(true),
            FALSE => Self::Bool(false),
            NULL => Self::Null,
            name => Self::Name(name.to_owned()),
        }
    }
}
