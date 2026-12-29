use typecast_core::{Decode, Encode};

use crate::{Error, Termbase, TermbaseReader, TermbaseWriter};

impl<T: Encode<Termbase>> Encode<Termbase> for [T] {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        writer.write_length(self.len())?;

        self.iter().try_for_each(|item| item.encode(writer))
    }
}

impl<T: Encode<Termbase>> Encode<Termbase> for Vec<T> {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        self.as_slice().encode(writer)
    }
}

impl<T: Decode<Termbase>> Decode<Termbase> for Vec<T> {
    fn decode(reader: &mut TermbaseReader<'_>) -> Result<Self, Error> {
        let count = reader.read_length()?;
        let mut items = Vec::with_capacity(count.min(reader.unread_values()));

        if count > 0 {
            reader.enter_item(0);

            for index in 0..count {
                if index > 0 {
                    reader.advance_item(index);
                }

                items.push(<T as Decode<Termbase>>::decode(reader)?);
            }

            reader.exit();
        }

        Ok(items)
    }
}

/// A presence flag, 1 or 0, then the value when present.
impl<T: Encode<Termbase>> Encode<Termbase> for Option<T> {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        Encode::<Termbase>::encode(&self.is_some(), writer)?;

        self.as_ref()
            .map_or(Ok(()), |value| Encode::<Termbase>::encode(value, writer))
    }
}

impl<T: Decode<Termbase>> Decode<Termbase> for Option<T> {
    fn decode(reader: &mut TermbaseReader<'_>) -> Result<Self, Error> {
        if <bool as Decode<Termbase>>::decode(reader)? {
            <T as Decode<Termbase>>::decode(reader).map(Some)
        } else {
            Ok(None)
        }
    }
}
