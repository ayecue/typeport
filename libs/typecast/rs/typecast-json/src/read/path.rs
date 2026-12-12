use std::borrow::Cow;
use std::fmt::{self, Display, Formatter};

#[derive(Debug, Default)]
pub(crate) struct JsonPath<'de> {
    segments: Vec<PathSegment<'de>>,
}

#[derive(Debug, Clone)]
pub(crate) enum PathSegment<'de> {
    Key(Cow<'de, str>),
    Index(usize),
}

impl<'de> JsonPath<'de> {
    pub(crate) fn push(&mut self, segment: PathSegment<'de>) {
        self.segments.push(segment);
    }

    pub(crate) fn pop(&mut self) {
        self.segments.pop();
    }

    pub(crate) fn advance_index(&mut self, index: usize) {
        if let Some(segment) = self.segments.last_mut() {
            *segment = PathSegment::Index(index);
        }
    }

    fn is_plain_key(key: &str) -> bool {
        !key.is_empty()
            && key
                .chars()
                .all(|character| character.is_alphanumeric() || matches!(character, '_' | '-'))
    }
}

impl Display for JsonPath<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        for (position, segment) in self.segments.iter().enumerate() {
            match segment {
                PathSegment::Key(key) if !Self::is_plain_key(key) => {
                    write!(formatter, "[{key:?}]")?;
                }
                PathSegment::Key(key) if position == 0 => formatter.write_str(key)?,
                PathSegment::Key(key) => write!(formatter, ".{key}")?,
                PathSegment::Index(index) => write!(formatter, "[{index}]")?,
            }
        }

        Ok(())
    }
}
