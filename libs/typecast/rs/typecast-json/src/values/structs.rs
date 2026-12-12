use crate::{Error, JsonOffset, JsonReader, JsonWriter};

/// A flattened struct shares its containing struct's JSON object.
pub trait JsonStruct: Sized {
    type FieldTable: Default;

    fn encode_fields(&self, writer: &mut JsonWriter) -> Result<(), Error>;

    /// `false` when `key` isn't a field.
    fn decode_field(
        fields: &mut Self::FieldTable,
        key: &str,
        reader: &mut JsonReader<'_>,
    ) -> Result<bool, Error>;

    /// An absent required field fails at `object`.
    fn finish_fields(
        fields: Self::FieldTable,
        reader: &JsonReader<'_>,
        object: JsonOffset,
    ) -> Result<Self, Error>;
}
