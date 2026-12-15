/// Lines exclude their `\n` or `\r\n`; invalid UTF-8 becomes U+FFFD.
pub(crate) struct LineBuffer<F> {
    line: Vec<u8>,
    callback: F,
}

impl<F: FnMut(&str)> LineBuffer<F> {
    pub(crate) fn new(callback: F) -> Self {
        Self {
            line: Vec::new(),
            callback,
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if byte == b'\n' {
                self.emit_line();
            } else {
                self.line.push(byte);
            }
        }
    }

    /// Passes on the last line when the stream ended without a line ending.
    pub(crate) fn end(&mut self) {
        if !self.line.is_empty() {
            self.emit_line();
        }
    }

    fn emit_line(&mut self) {
        let line = self.line.strip_suffix(b"\r").unwrap_or(&self.line);

        (self.callback)(&String::from_utf8_lossy(line));
        self.line.clear();
    }
}
