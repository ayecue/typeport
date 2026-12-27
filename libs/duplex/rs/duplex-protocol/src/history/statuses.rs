use typedef_schema::{HistoryFileError, Version};

use crate::model::Status;

#[cfg(test)]
#[path = "tests/statuses.rs"]
mod tests;

impl Status {
    #[must_use]
    pub fn encode_footer_extension(statuses: &[(Version, Status)]) -> Vec<u8> {
        let mut writer = StatusWriter::default();

        writer.write_varuint(statuses.len() as u64);
        for (version, status) in statuses {
            writer.write_varuint(u64::from(version.major));
            writer.write_varuint(u64::from(version.minor));

            match status {
                Status::Current => writer.write_varuint(0),
                Status::Unavailable => writer.write_varuint(1),
                Status::Deprecation(message) => {
                    writer.write_varuint(2);
                    writer.write_text(message);
                }
            }
        }

        writer.bytes
    }

    pub fn decode_footer_extension(
        bytes: &[u8],
    ) -> Result<Vec<(Version, Status)>, HistoryFileError> {
        if bytes.is_empty() {
            return Ok(Vec::new());
        }

        let mut reader = StatusReader { bytes, offset: 0 };
        let count = reader.read_varuint()?;
        let mut statuses = Vec::new();

        for _ in 0..count {
            let major = reader.read_varuint()?;
            let minor = reader.read_varuint()?;
            let version = Version::new(
                u16::try_from(major)
                    .map_err(|_| HistoryFileError::reject_entry("footer", "major exceeds u16"))?,
                u16::try_from(minor)
                    .map_err(|_| HistoryFileError::reject_entry("footer", "minor exceeds u16"))?,
            );
            let status = match reader.read_varuint()? {
                0 => Status::Current,
                1 => Status::Unavailable,
                2 => Status::Deprecation(reader.read_text()?),
                _ => return Err(HistoryFileError::reject_entry("footer", "unknown status")),
            };

            statuses.push((version, status));
        }

        if reader.offset != bytes.len() {
            return Err(HistoryFileError::reject_entry(
                "footer",
                "bytes follow statuses",
            ));
        }

        Ok(statuses)
    }
}

#[derive(Default)]
struct StatusWriter {
    bytes: Vec<u8>,
}

impl StatusWriter {
    fn write_varuint(&mut self, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;

            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }

            self.bytes.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn write_text(&mut self, text: &str) {
        self.write_varuint(text.len() as u64);
        self.bytes.extend_from_slice(text.as_bytes());
    }
}

struct StatusReader<'b> {
    bytes: &'b [u8],
    offset: usize,
}

impl StatusReader<'_> {
    fn read_varuint(&mut self) -> Result<u64, HistoryFileError> {
        let mut value = 0_u64;

        for index in 0..10 {
            let byte = *self
                .bytes
                .get(self.offset)
                .ok_or_else(|| HistoryFileError::reject_entry("footer", "truncated varuint"))?;

            self.offset += 1;
            value |= u64::from(byte & 0x7f) << (index * 7);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }

        Err(HistoryFileError::reject_entry(
            "footer",
            "varuint exceeds ten bytes",
        ))
    }

    fn read_text(&mut self) -> Result<String, HistoryFileError> {
        let length = self.read_varuint()?;
        let length = usize::try_from(length)
            .map_err(|_| HistoryFileError::reject_entry("footer", "text length exceeds usize"))?;
        let end = self
            .offset
            .checked_add(length)
            .ok_or_else(|| HistoryFileError::reject_entry("footer", "text length overflow"))?;
        let text = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| HistoryFileError::reject_entry("footer", "truncated text"))?;

        self.offset = end;

        std::str::from_utf8(text)
            .map(str::to_owned)
            .map_err(|_| HistoryFileError::reject_entry("footer", "status text is not UTF-8"))
    }
}
