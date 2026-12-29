use std::borrow::Cow;

use memchr::memchr;
use typedef_core::{Validation, ValidationError};

use crate::JsonKey;
use crate::error::{DecodeFailure, Error};
use crate::read::location::TextLocation;
use crate::read::path::{JsonPath, PathSegment};
use crate::read::syntax::JsonCursor;

/// The first syntax error takes precedence over value errors.
pub struct JsonReader<'de> {
    cursor: JsonCursor<'de>,
    utf8_error: Option<Error>,
    value_start: usize,
    key_start: usize,
    path: JsonPath<'de>,
    minor: u16,
    validates: bool,
    rejects_unknown_fields: bool,
    unknown_record_key_skip: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonOffset(usize);

impl<'de> JsonReader<'de> {
    /// A document that isn't UTF-8 fails the first read.
    pub fn new(bytes: &'de [u8]) -> Self {
        let (cursor, utf8_error) = match JsonCursor::new(bytes) {
            Ok(cursor) => (cursor, None),
            Err(error) => (
                JsonCursor::new(b"").expect("an empty document is UTF-8"),
                Some(error),
            ),
        };

        Self {
            cursor,
            utf8_error,
            value_start: 0,
            key_start: 0,
            path: JsonPath::default(),
            minor: typecast_core::NEWEST_MINOR,
            validates: false,
            rejects_unknown_fields: false,
            unknown_record_key_skip: false,
        }
    }

    #[must_use]
    pub fn with_minor(mut self, minor: u16) -> Self {
        self.minor = minor;

        self
    }

    #[must_use]
    pub fn with_validation(mut self, validates: bool) -> Self {
        self.validates = validates;

        self
    }

    /// Fails for an unknown object entry, such as a misspelled field, instead of skipping it as a newer minor's.
    #[must_use]
    pub fn with_unknown_field_rejection(mut self, rejection: bool) -> Self {
        self.rejects_unknown_fields = rejection;

        self
    }

    /// Skips a record entry whose key isn't a member of the key enumeration, such as a newer one's, instead of failing.
    #[must_use]
    pub fn with_unknown_record_key_skip(mut self, skip: bool) -> Self {
        self.unknown_record_key_skip = skip;

        self
    }

    pub fn minor(&self) -> u16 {
        self.minor
    }

    pub fn validates(&self) -> bool {
        self.validates
    }

    pub fn rejects_unknown_fields(&self) -> bool {
        self.rejects_unknown_fields
    }

    pub fn begin_value(&mut self) -> Result<JsonOffset, Error> {
        if let Some(error) = &self.utf8_error {
            return Err(error.clone());
        }

        self.cursor.skip_whitespace();
        self.value_start = self.cursor.index;

        if !matches!(
            self.cursor.peek(),
            Some(b'{' | b'[' | b'"' | b't' | b'f' | b'n' | b'-' | b'0'..=b'9')
        ) {
            return Err(self.cursor.fail_value_start());
        }

        Ok(JsonOffset(self.cursor.index))
    }

    pub fn verify_end(&self) -> Result<(), Error> {
        if let Some(error) = &self.utf8_error {
            return Err(error.clone());
        }

        self.cursor.verify_end()
    }

    pub fn is_null(&mut self) -> Result<bool, Error> {
        self.begin_value()?;

        Ok(self.cursor.peek() == Some(b'n'))
    }

    pub fn read_null(&mut self) -> Result<(), Error> {
        self.begin_value()?;

        if self.cursor.peek() != Some(b'n') {
            return Err(self.fail_type("null"));
        }

        self.cursor.skip_keyword("null")
    }

    pub fn read_bool(&mut self) -> Result<bool, Error> {
        self.begin_value()?;

        match self.cursor.peek() {
            Some(b't') => self.cursor.skip_keyword("true").map(|()| true),
            Some(b'f') => self.cursor.skip_keyword("false").map(|()| false),
            _ => Err(self.fail_type("a boolean")),
        }
    }

    /// Borrowed unless the string contains escapes.
    pub fn read_str(&mut self) -> Result<Cow<'de, str>, Error> {
        self.begin_value()?;

        if self.cursor.peek() != Some(b'"') {
            return Err(self.fail_type("a string"));
        }

        self.read_string_token()
    }

    pub fn read_number(&mut self) -> Result<&'de str, Error> {
        self.begin_value()?;

        if !matches!(self.cursor.peek(), Some(b'-' | b'0'..=b'9')) {
            return Err(self.fail_type("a number"));
        }

        let start = self.cursor.index;

        self.cursor.skip_number()?;

        Ok(&self.cursor.text[start..self.cursor.index])
    }

    pub(crate) fn read_small_integer(&mut self) -> Result<Option<i64>, Error> {
        self.begin_value()?;

        let bytes = self.cursor.text.as_bytes();
        let start = self.cursor.index;
        let first = bytes.get(start).copied();

        if !matches!(first, Some(b'-' | b'0'..=b'9')) {
            return Err(self.fail_type("a number"));
        }

        let (negative, mut index) = if first == Some(b'-') {
            (true, start + 1)
        } else {
            (false, start)
        };

        let value = match bytes.get(index).copied() {
            Some(b'0') => {
                index += 1;

                0_i64
            }
            Some(digit @ b'1'..=b'9') => {
                let mut acc = i64::from(digit - b'0');
                let mut digits = 1_usize;

                index += 1;
                while let Some(&byte) = bytes.get(index) {
                    if !byte.is_ascii_digit() {
                        break;
                    }

                    digits += 1;
                    if digits > 18 {
                        return Ok(None);
                    }

                    acc = acc * 10 + i64::from(byte - b'0');
                    index += 1;
                }

                if negative { -acc } else { acc }
            }
            _ => return Ok(None),
        };

        if matches!(bytes.get(index), Some(b'.' | b'e' | b'E')) {
            return Ok(None);
        }

        self.cursor.index = index;

        Ok(Some(value))
    }

    pub fn read_array(
        &mut self,
        mut read_item: impl FnMut(&mut Self) -> Result<(), Error>,
    ) -> Result<usize, Error> {
        self.begin_value()?;

        if self.cursor.peek() != Some(b'[') {
            return Err(self.fail_type("an array"));
        }

        self.cursor.enter()?;
        self.cursor.index += 1;
        self.cursor.skip_whitespace();

        if self.cursor.peek() == Some(b']') {
            self.cursor.exit(b']', "")?;

            return Ok(0);
        }

        self.path.push(PathSegment::Index(0));

        let mut count = 0;

        loop {
            self.path.advance_index(count);
            read_item(self)?;
            count += 1;

            if self.cursor.end_entry(b']', "expected `,` or `]`")? {
                break;
            }
        }

        self.path.pop();

        Ok(count)
    }

    /// `read_entry` returns `false` to skip the entry's value.
    pub fn read_object(
        &mut self,
        mut read_entry: impl FnMut(&mut Self, &str) -> Result<bool, Error>,
    ) -> Result<usize, Error> {
        self.begin_value()?;

        if self.cursor.peek() != Some(b'{') {
            return Err(self.fail_type("an object"));
        }

        self.cursor.enter()?;
        self.cursor.index += 1;
        self.cursor.skip_whitespace();

        if self.cursor.peek() == Some(b'}') {
            self.cursor.exit(b'}', "")?;

            return Ok(0);
        }

        let mut count = 0;

        loop {
            self.cursor.begin_key()?;

            let key_start = self.cursor.index;
            let key = self.read_string_token()?;

            self.cursor.expect_colon()?;
            self.key_start = key_start;
            self.path.push(PathSegment::Key(key.clone()));

            if !read_entry(self, &key)? {
                self.skip()?;
            }

            self.path.pop();
            count += 1;

            if self.cursor.end_entry(b'}', "expected `,` or `}`")? {
                return Ok(count);
            }
        }
    }

    /// Replaces the value of an earlier entry with the key, as `JSON.parse` does.
    pub fn read_field<T: typecast_core::ValidatedDecode<crate::Json>>(
        &mut self,
        slot: &mut Option<T>,
        validation: &Validation,
    ) -> Result<(), Error> {
        *slot = Some(T::decode_with_validation(self, validation)?);

        Ok(())
    }

    pub fn read_record_key<K: JsonKey>(&mut self, text: &str) -> Result<Option<K>, Error> {
        match K::decode_key(text) {
            Ok(key) => Ok(Some(key)),
            Err(_) if self.unknown_record_key_skip => {
                self.skip()?;

                Ok(None)
            }
            Err(failure) => Err(self.fail_key(failure)),
        }
    }

    /// Checks the skipped value's syntax.
    pub fn skip(&mut self) -> Result<(), Error> {
        self.begin_value()?;

        self.cursor.skip_value()
    }

    pub fn fail(&self, failure: DecodeFailure) -> Error {
        self.fail_at(JsonOffset(self.value_start), failure)
    }

    pub fn fail_at(&self, offset: JsonOffset, failure: DecodeFailure) -> Error {
        self.find_syntax_error().unwrap_or_else(|| Error::Decode {
            failure,
            location: self.locate(offset),
        })
    }

    pub fn fail_key(&self, failure: DecodeFailure) -> Error {
        self.fail_at(self.key_offset(), failure)
    }

    pub fn key_offset(&self) -> JsonOffset {
        JsonOffset(self.key_start)
    }

    pub fn fail_validation(
        &self,
        offset: JsonOffset,
        error: ValidationError,
        validation: &Validation,
    ) -> Error {
        self.find_syntax_error().unwrap_or_else(|| Error::Invalid {
            description: if error.path.is_empty() {
                validation.describe(error.requirement)
            } else {
                error.requirement.to_string()
            },
            error,
            location: Some(self.locate(offset)),
        })
    }

    fn find_syntax_error(&self) -> Option<Error> {
        match &self.utf8_error {
            Some(error) => Some(error.clone()),
            None => JsonCursor::find_syntax_error(self.cursor.text),
        }
    }

    fn locate(&self, offset: JsonOffset) -> crate::error::Location {
        TextLocation::new(self.cursor.text).locate(self.path.to_string(), offset.0)
    }

    fn fail_type(&self, target: &'static str) -> Error {
        let actual = match self.cursor.peek() {
            Some(b'n') => "null",
            Some(b't' | b'f') => "a boolean",
            Some(b'"') => "a string",
            Some(b'[') => "an array",
            Some(b'{') => "an object",
            _ => "a number",
        };

        self.fail(DecodeFailure::TypeMismatch { target, actual })
    }

    fn read_string_token(&mut self) -> Result<Cow<'de, str>, Error> {
        let start = self.cursor.index;
        let has_escape = self.cursor.skip_string()?;
        let content = &self.cursor.text[start + 1..self.cursor.index - 1];

        if !has_escape {
            return Ok(Cow::Borrowed(content));
        }

        let mut text = String::with_capacity(content.len());
        let bytes = content.as_bytes();
        let mut index = memchr(b'\\', bytes).unwrap_or(content.len());

        text.push_str(&content[..index]);

        while index < bytes.len() {
            let (character, length) = Self::decode_escape(&content[index..]);

            text.push(character);
            index += length;

            let is_escape_next = bytes.get(index) == Some(&b'\\');

            if is_escape_next {
                continue;
            }

            let run_end =
                memchr(b'\\', &bytes[index..]).map_or(content.len(), |offset| index + offset);

            text.push_str(&content[index..run_end]);
            index = run_end;
        }

        Ok(Cow::Owned(text))
    }

    /// The cursor already validated `escape`.
    fn decode_escape(escape: &str) -> (char, usize) {
        let parse_hex = |offset: usize| {
            u32::from_str_radix(&escape[offset..offset + 4], 16)
                .expect("the cursor checks the hex digits")
        };

        match escape.as_bytes()[1] {
            b'b' => ('\u{8}', 2),
            b'f' => ('\u{c}', 2),
            b'n' => ('\n', 2),
            b'r' => ('\r', 2),
            b't' => ('\t', 2),
            b'u' => {
                let high_surrogate = parse_hex(2);

                if (0xd800..0xdc00).contains(&high_surrogate) {
                    let low_surrogate = parse_hex(8);
                    let character = char::from_u32(
                        0x10000 + ((high_surrogate - 0xd800) << 10) + (low_surrogate - 0xdc00),
                    )
                    .expect("the cursor pairs surrogates");

                    (character, 12)
                } else {
                    (
                        char::from_u32(high_surrogate)
                            .expect("the cursor rejects unpaired surrogates"),
                        6,
                    )
                }
            }
            byte => (char::from(byte), 2),
        }
    }
}
