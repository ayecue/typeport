use std::fmt::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::CodecError;

#[derive(Default)]
pub struct Events {
    line: Vec<u8>,
    sequence: Option<u64>,
    batch: Option<Vec<u8>>,
}

impl Events {
    pub const HEARTBEAT: &'static [u8] = b": alive\n\n";
    pub const PREAMBLE: &'static [u8] = b": open\n\n";

    pub fn append(output: &mut String, sequence: u64, batch: &[u8]) {
        let _ = write!(output, "id: {sequence}\ndata: ");

        STANDARD.encode_string(batch, output);
        output.push_str("\n\n");
    }

    pub fn is_complete(&self) -> bool {
        self.line.is_empty() && self.sequence.is_none() && self.batch.is_none()
    }

    pub fn read(
        &mut self,
        input: &mut &[u8],
        limit: usize,
    ) -> Result<Option<(u64, Vec<u8>)>, CodecError> {
        while !input.is_empty() {
            let count = input
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(input.len());

            if self.line.len() + count > limit.div_ceil(3).saturating_mul(4).saturating_add(32) {
                return Err(CodecError);
            }

            self.line.extend_from_slice(&input[..count]);
            *input = &input[count..];
            if input.is_empty() {
                return Ok(None);
            }

            *input = &input[1..];

            let line = std::str::from_utf8(&self.line)
                .map_err(|_| CodecError)?
                .trim_end_matches('\r');

            if line.is_empty() {
                self.line.clear();

                match (self.sequence.take(), self.batch.take()) {
                    (None, None) => continue,
                    (Some(id), Some(batch)) => return Ok(Some((id, batch))),
                    _ => return Err(CodecError),
                }
            }

            if let Some(value) = line.strip_prefix("id:") {
                let id = value.trim().parse().map_err(|_| CodecError)?;

                if id == 0 || self.sequence.replace(id).is_some() {
                    return Err(CodecError);
                }
            } else if let Some(value) = line.strip_prefix("data:") {
                let batch = STANDARD.decode(value.trim()).map_err(|_| CodecError)?;

                if batch.is_empty() || batch.len() > limit || self.batch.replace(batch).is_some() {
                    return Err(CodecError);
                }
            } else if !line.starts_with(':') {
                return Err(CodecError);
            }

            self.line.clear();
        }

        Ok(None)
    }
}
