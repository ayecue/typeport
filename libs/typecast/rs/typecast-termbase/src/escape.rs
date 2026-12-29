/// The escaping of a string's text: a printed line ends at a line feed or a carriage return and the terminal
/// extension's line at BEL or ESC, so the text carries each of them and the escape character `~` as `~` and a letter.
/// Every `~` of a written text starts an escape and no letter is `~`, so readers may also replace the escapes one
/// after another as long as `~t` comes last.
pub struct Escape;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeFailure {
    Unknown(char),
    End,
}

impl Escape {
    pub const CHARACTER: char = '~';
    /// Each escaped character and its letter, in the order a reader may replace them.
    pub const TABLE: [(char, char); 5] = [
        ('\n', 'n'),
        ('\r', 'r'),
        ('\u{7}', 'a'),
        ('\u{1b}', 'e'),
        (Self::CHARACTER, 't'),
    ];

    #[must_use]
    pub fn find_letter(character: char) -> Option<char> {
        Self::TABLE
            .iter()
            .find(|(entry, _)| *entry == character)
            .map(|(_, letter)| *letter)
    }

    #[must_use]
    pub fn find_character(letter: char) -> Option<char> {
        Self::TABLE
            .iter()
            .find(|(_, entry)| *entry == letter)
            .map(|(character, _)| *character)
    }

    /// Returns the written length in UTF-16 units.
    pub fn write(text: &str, buffer: &mut String) -> usize {
        let bytes = text.as_bytes();
        let first = Self::find_escape(bytes, 0);

        if first >= bytes.len() {
            buffer.push_str(text);

            return Self::utf16_len(text);
        }

        buffer.reserve(bytes.len() + 8);

        let mut start = 0;
        let mut index = first;
        let mut length = 0;

        loop {
            if index > start {
                let slice = &text[start..index];

                buffer.push_str(slice);
                length += Self::utf16_len(slice);
            }

            if index >= bytes.len() {
                break;
            }

            let letter = Self::find_letter_byte(bytes[index]).expect("escape byte");

            buffer.push(Self::CHARACTER);
            buffer.push(letter);
            length += 2;
            start = index + 1;
            index = Self::find_escape(bytes, start);
        }

        length
    }

    pub fn read(text: &str) -> Result<String, EscapeFailure> {
        let bytes = text.as_bytes();
        let Some(first) = memchr::memchr(b'~', bytes) else {
            return Ok(text.to_owned());
        };

        let mut result = String::with_capacity(text.len());
        let mut start = 0;
        let mut pos = first;

        loop {
            if pos > start {
                result.push_str(&text[start..pos]);
            }

            let next_start = pos + 1;
            let letter = text[next_start..]
                .chars()
                .next()
                .ok_or(EscapeFailure::End)?;

            result.push(Self::find_character(letter).ok_or(EscapeFailure::Unknown(letter))?);
            start = next_start + letter.len_utf8();

            if let Some(rel) = memchr::memchr(b'~', &bytes[start..]) {
                pos = start + rel;
            } else {
                result.push_str(&text[start..]);
                break;
            }
        }

        Ok(result)
    }

    #[inline]
    fn find_letter_byte(byte: u8) -> Option<char> {
        match byte {
            b'\n' => Some('n'),
            b'\r' => Some('r'),
            0x07 => Some('a'),
            0x1b => Some('e'),
            b'~' => Some('t'),
            _ => None,
        }
    }

    #[inline]
    fn utf16_len(text: &str) -> usize {
        if text.is_ascii() {
            return text.len();
        }

        let mut units = 0;

        for &byte in text.as_bytes() {
            // Count UTF-8 leading bytes (not 10xx_xxxx) plus an extra unit for 4-byte scalars (>= 0xF0).
            units += usize::from((byte & 0xC0) != 0x80) + usize::from(byte >= 0xF0);
        }

        units
    }

    #[inline]
    fn find_escape(bytes: &[u8], mut index: usize) -> usize {
        const LO: u64 = 0x0101_0101_0101_0101;
        const HI: u64 = 0x8080_8080_8080_8080;
        const LF: u64 = 0x0A0A_0A0A_0A0A_0A0A;
        const CR: u64 = 0x0D0D_0D0D_0D0D_0D0D;
        const BEL: u64 = 0x0707_0707_0707_0707;
        const ESC: u64 = 0x1B1B_1B1B_1B1B_1B1B;
        const TILDE: u64 = 0x7E7E_7E7E_7E7E_7E7E;

        #[inline]
        fn has_zero_byte(word: u64) -> u64 {
            word.wrapping_sub(LO) & !word & HI
        }

        while index + 8 <= bytes.len() {
            let word = u64::from_le_bytes(bytes[index..index + 8].try_into().expect("8 bytes"));
            let hits = has_zero_byte(word ^ LF)
                | has_zero_byte(word ^ CR)
                | has_zero_byte(word ^ BEL)
                | has_zero_byte(word ^ ESC)
                | has_zero_byte(word ^ TILDE);

            if hits != 0 {
                return index + (hits.trailing_zeros() as usize / 8);
            }

            index += 8;
        }

        while index < bytes.len() {
            if matches!(bytes[index], b'\n' | b'\r' | 0x07 | 0x1b | b'~') {
                return index;
            }

            index += 1;
        }

        bytes.len()
    }
}
