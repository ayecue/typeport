use super::StringLayout;

/// A bounded destination. Encoders can move or discard this borrow, but cannot
/// retrieve the buffer, change the bound or edit any previously written byte.
pub struct Append<'a> {
    bytes: &'a mut Vec<u8>,
    limit: usize,
    overflow: &'a mut usize,
    minor: u16,
    layout: &'static StringLayout,
}

impl<'a> Append<'a> {
    pub fn new(
        bytes: &'a mut Vec<u8>,
        limit: usize,
        overflow: &'a mut usize,
        minor: u16,
        layout: &'static StringLayout,
    ) -> Self {
        Self {
            bytes,
            limit,
            overflow,
            minor,
            layout,
        }
    }

    pub fn reborrow(&mut self, minor: u16, layout: &'static StringLayout) -> Append<'_> {
        Append::new(self.bytes, self.limit, self.overflow, minor, layout)
    }

    pub fn minor(&self) -> u16 {
        self.minor
    }

    pub fn layout(&self) -> &'static StringLayout {
        self.layout
    }

    #[inline]
    fn fits(&mut self, additional: usize) -> bool {
        if *self.overflow != 0 {
            *self.overflow = self.overflow.saturating_add(additional);

            return false;
        }

        if additional <= self.limit.saturating_sub(self.bytes.len()) {
            return true;
        }

        *self.overflow = self.bytes.len().saturating_add(additional);

        false
    }

    #[inline]
    pub fn write_byte(&mut self, byte: u8) {
        if self.fits(1) {
            self.bytes.push(byte);
        }
    }

    #[inline]
    pub fn write_raw(&mut self, bytes: &[u8]) {
        if self.fits(bytes.len()) {
            self.bytes.extend_from_slice(bytes);
        }
    }

    /// Append the first `length` bytes. Return false without appending if the iterator ends
    /// early or the range exceeds the limit. Excess input is left unread.
    pub fn write_iter(&mut self, length: usize, bytes: impl Iterator<Item = u8>) -> bool {
        if !self.fits(length) {
            return false;
        }

        let start = self.bytes.len();

        self.bytes.extend(bytes.take(length));
        if self.bytes.len() - start != length {
            self.bytes.truncate(start);

            return false;
        }

        true
    }

    pub fn write_zeroes(&mut self, length: usize) -> Option<&mut [u8]> {
        if !self.fits(length) {
            return None;
        }

        let start = self.bytes.len();

        self.bytes.resize(start + length, 0);

        Some(&mut self.bytes[start..])
    }
}
