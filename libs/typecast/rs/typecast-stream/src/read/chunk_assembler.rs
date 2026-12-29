#[derive(Debug, PartialEq, Eq)]
pub enum ChunkOutcome {
    Incomplete,
    Complete(Vec<u8>),
    /// After refusal or exceeding the limit, chunks are discarded through the record's last chunk.
    Refusal,
}

#[derive(Debug, Default)]
pub struct ChunkAssembler {
    bytes: Vec<u8>,
    limit: Option<usize>,
    refuses: bool,
}

impl ChunkAssembler {
    /// `is_last_chunk` marks the record's last chunk; `limit` receives its first chunk and returns the maximum record length,
    /// or `None` to refuse it.
    pub fn add(
        &mut self,
        chunk: &[u8],
        is_last_chunk: bool,
        limit: impl FnOnce(&[u8]) -> Option<usize>,
    ) -> ChunkOutcome {
        if self.limit.is_none() && !self.refuses {
            self.limit = limit(chunk);
            self.refuses = self.limit.is_none();
        }

        let length = self.bytes.len() + chunk.len();
        let Some(limit) = self.limit.filter(|&limit| length <= limit) else {
            self.bytes.clear();
            self.limit = None;
            self.refuses = !is_last_chunk;

            return ChunkOutcome::Refusal;
        };

        if length > self.bytes.capacity() {
            // Once at least half the record has arrived, include its tail in
            // this allocation. A header must not trigger a large reserve by itself.
            if is_last_chunk {
                self.bytes.reserve_exact(chunk.len());
            } else if limit - length <= length {
                self.bytes.reserve_exact(limit - self.bytes.len());
            }
        }

        self.bytes.extend_from_slice(chunk);
        if !is_last_chunk {
            return ChunkOutcome::Incomplete;
        }

        self.limit = None;

        ChunkOutcome::Complete(std::mem::take(&mut self.bytes))
    }

    pub fn clear(&mut self) {
        self.bytes.clear();
        self.limit = None;
        self.refuses = false;
    }
}
