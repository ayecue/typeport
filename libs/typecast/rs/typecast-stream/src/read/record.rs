use std::fmt;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone)]
pub struct Record {
    buffer: Rc<[u8]>,
    range: Range<usize>,
}

impl Record {
    #[must_use]
    pub fn new(buffer: Rc<[u8]>, range: Range<usize>) -> Self {
        assert!(
            range.start <= range.end && range.end <= buffer.len(),
            "a record's range is within its buffer"
        );

        Self { buffer, range }
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.buffer[self.range.clone()]
    }

    #[must_use]
    pub fn buffer(&self) -> &Rc<[u8]> {
        &self.buffer
    }

    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
}

impl<T: Into<Rc<[u8]>>> From<T> for Record {
    fn from(bytes: T) -> Self {
        let buffer = bytes.into();
        let range = 0..buffer.len();

        Self { buffer, range }
    }
}

impl AsRef<[u8]> for Record {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl fmt::Debug for Record {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("Record")
            .field(&self.as_slice())
            .finish()
    }
}
