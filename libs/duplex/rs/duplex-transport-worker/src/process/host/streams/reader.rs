use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncReadExt};

use super::StderrLineCallback;
use super::line_buffer::LineBuffer;
use crate::process::host::lifecycle::ProcessState;

pub(crate) struct StderrReader {
    tail: usize,
    lines: Option<LineBuffer<StderrLineCallback>>,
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
            lines: lines.map(LineBuffer::new),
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
            if let Some(lines) = &mut self.lines {
                lines.push(chunk);
            }
        }

        if let Some(lines) = &mut self.lines {
            lines.end();
        }
    }
}

impl Drop for StderrReader {
    fn drop(&mut self) {
        self.state.end_stderr();
    }
}
