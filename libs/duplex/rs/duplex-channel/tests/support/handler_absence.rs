use std::any::type_name;

#[expect(unused_imports, reason = "only an unwanted export uses it")]
use duplex_channel::*;
use names::*;

/// An export of `duplex_channel` with one of these names makes it ambiguous below, which fails the build.
mod names {
    pub struct HandlerError;
    pub struct HandlerThread;
    pub struct ResponseWriter;
}

pub struct HandlerNames;

impl HandlerNames {
    pub fn resolve() -> [&'static str; 3] {
        [
            type_name::<HandlerError>(),
            type_name::<HandlerThread>(),
            type_name::<ResponseWriter>(),
        ]
    }
}
