//! Typedef values as two texts for channels that carry only printable text, such as a terminal print: their numbers,
//! decimal and separated by commas, and their strings, concatenated. Values are written field by field in recorded
//! order:
//!
//! - an integer, a `bool` (0 or 1) or an enumeration member's value is one number;
//! - an `f64` is one number: written as the shortest decimal that reads back as the same double, read as an
//!   integer, a decimal or an exponent form ([`TermbaseReader::read_float`]), and never `NaN` or infinite;
//! - a struct is its fields;
//! - a list is its count, then its items;
//! - a union value is its variant index, then the variant's fields;
//! - a string is its escaped text in the strings and that text's length in UTF-16 units as a number: line feed, carriage
//!   return, BEL, ESC and `~` are `~n`, `~r`, `~a`, `~e` and `~t` ([`Escape`]), so a written line contains none of the
//!   first four and every `~` starts an escape;
//! - a unit list (a list of unsigned integers written with [`TermbaseWriter::write_units`]) is its count of units as a
//!   number and its items in the strings as varuints of units, characters U+4000 to U+BFFF carrying 15 bits each: 14-bit
//!   groups, least significant first, each unit but the last with bit 14 set, so values below 16,384 are one unit.
//!
//! Values are written at a minor of their schema ([`TermbaseWriter::set_minor`]) and read at the minor they were
//! written at ([`TermbaseReader::with_minor`]), as in the binary codec:
//!
//! - a writer omits the fields a later minor adds, and a member or variant a later minor adds fails with
//!   [`Error::Unavailable`], which names it, its minor and the writer's, so an older reader never misreads it;
//! - a reader gives a field its data's minor lacks the field's fill, else its default; the layout requires one of a
//!   field added after minor 0, and rejects optional fields;
//! - the text doesn't delimit values, so a reader can't skip the fields of a newer minor than its own: a channel
//!   carries the writer's minor, such as in a header line, and refuses a newer one.
mod codec;
mod error;
mod escape;
mod read;
mod units;
mod values;
mod write;

pub use codec::Termbase;
pub use error::{Error, FieldFailure};
pub use escape::{Escape, EscapeFailure};
pub use read::reader::TermbaseReader;
pub use typecast_binary::{DecodeFailure, EncodeFailure};
pub use units::Unit;
pub use write::writer::TermbaseWriter;

/// Code generated for the runtime contract 0.1 refers to this constant, so a runtime without it fails to compile.
pub const GENERATED_CODE_0_1: () = ();
