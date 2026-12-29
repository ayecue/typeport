mod append;
pub(crate) mod error;

pub use append::Append;
use typedef_core::{Validatable, Validation};

use crate::CodecError;

pub const NEWEST_MINOR: u16 = u16::MAX;

/// Binary string encodings for one value. Lists and nullable values inherit
/// their element's layout; declared types select layouts for their own fields.
#[derive(Debug)]
pub enum StringLayout {
    Utf8,
    Utf16Le,
    Record {
        key: &'static Self,
        value: &'static Self,
    },
}

impl StringLayout {
    #[must_use]
    pub fn record_layouts(&self) -> (&'static Self, &'static Self) {
        match self {
            Self::Record { key, value } => (key, value),
            _ => (&Self::Utf8, &Self::Utf8),
        }
    }
}

pub trait Codec: Sized + 'static {
    type Writer;
    type Reader<'de>;
    type Error: CodecError;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> Self::Writer;

    fn into_bytes(writer: Self::Writer) -> Vec<u8>;

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> Self::Reader<'_>;

    fn verify_end(reader: &Self::Reader<'_>) -> Result<(), Self::Error>;

    /// Text codecs retain their native representation.
    fn write_with_layout<T>(
        writer: &mut Self::Writer,
        _: &'static StringLayout,
        write: impl FnOnce(&mut Self::Writer) -> T,
    ) -> T {
        write(writer)
    }

    fn read_with_layout<'de, T>(
        reader: &mut Self::Reader<'de>,
        _: &'static StringLayout,
        read: impl FnOnce(&mut Self::Reader<'de>) -> T,
    ) -> T {
        read(reader)
    }

    fn to_bytes<T: Encode<Self> + ?Sized>(value: &T) -> Result<Vec<u8>, Self::Error> {
        let mut writer = Self::create_writer(Vec::new(), NEWEST_MINOR);

        value.encode(&mut writer)?;

        Ok(Self::into_bytes(writer))
    }

    fn from_bytes<T: Decode<Self>>(bytes: &[u8]) -> Result<T, Self::Error> {
        let mut reader = Self::create_reader(bytes, NEWEST_MINOR, false);
        let value = T::decode(&mut reader)?;

        Self::verify_end(&reader)?;

        Ok(value)
    }
}

pub trait Encode<C: Codec> {
    /// Encode directly when supported. An encoder requiring an owned writer
    /// receives an empty buffer even when nested in a generated value.
    fn encode_append(&self, mut output: Append<'_>) -> Result<(), C::Error> {
        let mut writer = C::create_writer(Vec::new(), output.minor());

        C::write_with_layout(&mut writer, output.layout(), |writer| self.encode(writer))?;
        output.write_raw(&C::into_bytes(writer));

        Ok(())
    }

    fn encode_append_items(items: &[Self], mut output: Append<'_>) -> Result<(), C::Error>
    where
        Self: Sized,
    {
        items.iter().try_for_each(|item| {
            item.encode_append(output.reborrow(output.minor(), output.layout()))
        })
    }

    /// Fails for a value the writer's minor doesn't declare, such as a newer variant.
    fn encode(&self, writer: &mut C::Writer) -> Result<(), C::Error>;

    /// Writes consecutive items without a length prefix. Overrides must produce
    /// the same bytes and errors as encoding the items individually in order.
    fn encode_items(items: &[Self], writer: &mut C::Writer) -> Result<(), C::Error>
    where
        Self: Sized,
    {
        items.iter().try_for_each(|item| item.encode(writer))
    }

    /// Optional specialized encoding for `list<Self?>` (returns `Ok(true)` if handled).
    fn encode_option_items(
        _items: &[Option<Self>],
        _writer: &mut C::Writer,
    ) -> Result<bool, C::Error>
    where
        Self: Sized,
    {
        Ok(false)
    }

    /// Optional specialized append encoding for `list<Self?>` (returns `Ok(true)` if handled).
    fn encode_append_option_items(
        _items: &[Option<Self>],
        _output: Append<'_>,
    ) -> Result<bool, C::Error>
    where
        Self: Sized,
    {
        Ok(false)
    }
}

pub trait Decode<C: Codec>: Sized {
    fn decode(reader: &mut C::Reader<'_>) -> Result<Self, C::Error>;

    /// Reads `length` consecutive items after their length prefix. `capacity`
    /// bounds the initial allocation for an untrusted length. Overrides must
    /// preserve scalar decoding's errors and reader position.
    fn decode_items(
        reader: &mut C::Reader<'_>,
        length: usize,
        capacity: usize,
    ) -> Result<Vec<Self>, C::Error> {
        collect_items(length, capacity, || Self::decode(reader))
    }

    /// Optional specialized decoding for `list<Self?>` (returns `Ok(Some(...))` if handled).
    fn decode_option_items(
        _reader: &mut C::Reader<'_>,
        _length: usize,
        _capacity: usize,
    ) -> Result<Option<Vec<Option<Self>>>, C::Error> {
        Ok(None)
    }
}

pub trait BorrowDecode<'de, C: Codec>: Sized {
    fn decode_ref(reader: &mut C::Reader<'de>) -> Result<Self, C::Error>;

    fn decode_ref_items(
        reader: &mut C::Reader<'de>,
        length: usize,
        capacity: usize,
    ) -> Result<Vec<Self>, C::Error> {
        collect_items(length, capacity, || Self::decode_ref(reader))
    }

    /// Optional specialized borrowed decoding for `list<Self?>`.
    fn decode_ref_option_items(
        _reader: &mut C::Reader<'de>,
        _length: usize,
        _capacity: usize,
    ) -> Result<Option<Vec<Option<Self>>>, C::Error> {
        Ok(None)
    }

    /// Checks `validation` only when the reader validates.
    fn decode_ref_with_validation(
        reader: &mut C::Reader<'de>,
        validation: &Validation,
    ) -> Result<Self, C::Error>;

    /// Optional specialized validated borrowed decoding for `list<Self>`.
    fn decode_ref_items_with_validation(
        _reader: &mut C::Reader<'de>,
        _length: usize,
        _capacity: usize,
        _validation: &Validation,
    ) -> Result<Option<Vec<Self>>, C::Error> {
        Ok(None)
    }
}

fn collect_items<T, E>(
    length: usize,
    capacity: usize,
    mut decode: impl FnMut() -> Result<T, E>,
) -> Result<Vec<T>, E> {
    let mut items = Vec::with_capacity(capacity.min(length));

    for _ in 0..length {
        items.push(decode()?);
    }

    Ok(items)
}

pub trait ValidatedEncode<C: Codec>: Encode<C> + Validatable {}

impl<C: Codec, T: Encode<C> + Validatable + ?Sized> ValidatedEncode<C> for T {}

pub trait ValidatedDecode<C: Codec>: Decode<C> {
    /// Checks `validation` only when the reader validates.
    fn decode_with_validation(
        reader: &mut C::Reader<'_>,
        validation: &Validation,
    ) -> Result<Self, C::Error>;

    /// Optional specialized validated decoding for `list<Self>`.
    fn decode_items_with_validation(
        _reader: &mut C::Reader<'_>,
        _length: usize,
        _capacity: usize,
        _validation: &Validation,
    ) -> Result<Option<Vec<Self>>, C::Error> {
        Ok(None)
    }
}

impl<C: Codec, T: Encode<C> + ?Sized> Encode<C> for &T {
    fn encode_append(&self, output: Append<'_>) -> Result<(), C::Error> {
        (**self).encode_append(output)
    }

    fn encode(&self, writer: &mut C::Writer) -> Result<(), C::Error> {
        (**self).encode(writer)
    }
}

impl<C: Codec, T: Encode<C> + ?Sized> Encode<C> for Box<T> {
    fn encode_append(&self, output: Append<'_>) -> Result<(), C::Error> {
        (**self).encode_append(output)
    }

    fn encode(&self, writer: &mut C::Writer) -> Result<(), C::Error> {
        (**self).encode(writer)
    }
}
