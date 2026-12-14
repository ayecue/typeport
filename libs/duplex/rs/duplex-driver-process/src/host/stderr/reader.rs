use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncReadExt};

use super::StderrLineCallback;
use crate::host::process::ProcessState;

pub(crate) struct StderrReader {
    tail: usize,
    lines: Option<StderrLineCallback>,
    line: Vec<u8>,
    state: Arc<ProcessState>,
}

impl StderrReader {
    const CHUNK: usize = 4096;

    pub(crate) fn new(
        tail: usize,
        lines: Option<StderrLineCallback>,
        state: Arc<ProcessState>,
    ) -> Self {
        Self {
            tail,
            lines,
            line: Vec::new(),
            state,
        }
    }

    pub(crate) async fn read(mut self, mut stderr: impl AsyncRead + Unpin) {
        let mut buffer = vec![0; Self::CHUNK];

        loop {
            let count = match stderr.read(&mut buffer).await {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) => {
                    self.state.append_stderr(
                        format!("\n[the error output can't be read: {error}]").as_bytes(),
                        self.tail,
                    );

                    break;
                }
            };
            let chunk = &buffer[..count];

            self.state.append_stderr(chunk, self.tail);
            if self.lines.is_some() {
                self.split_lines(chunk);
            }
        }

        if !self.line.is_empty() {
            self.emit_line();
        }

        self.state.end_stderr();
    }

    fn split_lines(&mut self, chunk: &[u8]) {
        for &byte in chunk {
            if byte == b'\n' {
                self.emit_line();
            } else {
                self.line.push(byte);
            }
        }
    }

    fn emit_line(&mut self) {
        let line = self.line.strip_suffix(b"\r").unwrap_or(&self.line);

        if let Some(lines) = &mut self.lines {
            lines(&String::from_utf8_lossy(line));
        }

        self.line.clear();
    }
}
