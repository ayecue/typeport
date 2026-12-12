use typecast_json::{DecodeFailure, Error, Location};

pub fn create_syntax_error(message: &'static str, line: u32, column: u32) -> Error {
    Error::Decode {
        failure: DecodeFailure::Syntax(message),
        location: Location {
            path: String::new(),
            line,
            column,
        },
    }
}
