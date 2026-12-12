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
        if !text.contains(|character| Self::find_letter(character).is_some()) {
            buffer.push_str(text);

            return text.encode_utf16().count();
        }

        let mut length = 0;

        for character in text.chars() {
            match Self::find_letter(character) {
                Some(letter) => {
                    buffer.push(Self::CHARACTER);
                    buffer.push(letter);
                    length += 2;
                }
                None => {
                    buffer.push(character);
                    length += character.len_utf16();
                }
            }
        }

        length
    }

    pub fn read(text: &str) -> Result<String, EscapeFailure> {
        if !text.contains(Self::CHARACTER) {
            return Ok(text.to_owned());
        }

        let mut result = String::with_capacity(text.len());
        let mut characters = text.chars();

        while let Some(character) = characters.next() {
            if character != Self::CHARACTER {
                result.push(character);
                continue;
            }

            let letter = characters.next().ok_or(EscapeFailure::End)?;

            result.push(Self::find_character(letter).ok_or(EscapeFailure::Unknown(letter))?);
        }

        Ok(result)
    }
}
