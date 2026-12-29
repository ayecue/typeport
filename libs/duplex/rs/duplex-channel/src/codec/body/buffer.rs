use std::rc::Rc;

#[derive(Debug, Clone)]
pub(crate) enum BodyBuffer {
    Batch(Rc<[u8]>),
    // Retain the assembler's allocation. Converting a Vec to Rc<[u8]> copies every byte.
    Chunk(Rc<Vec<u8>>),
}

impl BodyBuffer {
    pub(crate) fn as_slice(&self) -> &[u8] {
        match self {
            Self::Batch(bytes) => bytes,
            Self::Chunk(bytes) => bytes,
        }
    }
}
