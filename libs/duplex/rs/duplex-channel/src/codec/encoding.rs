use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typecast_core::{
    BorrowDecode, Codec, Decode, Encode, NEWEST_MINOR, StringLayout, ValidatedDecode,
};
use typedef_core::Validation;

use super::ErrorMapper;

pub(crate) trait PayloadCodec: Codec {
    fn encode_into<T: Encode<Self>>(
        value: &T,
        frames: &mut BinaryWriter,
        layout: &'static StringLayout,
    ) -> Result<(), Error> {
        frames
            .append_with_layout::<Self, _>(value, layout)
            .map_err(ErrorMapper::map_codec)
    }

    fn encode_to_bytes<T: Encode<Self> + ?Sized>(
        value: &T,
        layout: &'static StringLayout,
    ) -> Result<Vec<u8>, Error> {
        if matches!(layout, StringLayout::Utf8) {
            return Self::to_bytes(value).map_err(ErrorMapper::map_codec);
        }

        let mut writer = Self::create_writer(Vec::new(), NEWEST_MINOR);

        Self::write_with_layout(&mut writer, layout, |writer| value.encode(writer))
            .map_err(ErrorMapper::map_codec)?;

        Ok(Self::into_bytes(writer))
    }

    fn decode_handshake<T: Decode<Self>>(
        bytes: &[u8],
        layout: &'static StringLayout,
    ) -> Result<T, Error> {
        if matches!(layout, StringLayout::Utf8) {
            return Self::from_bytes(bytes).map_err(ErrorMapper::map_codec);
        }

        let mut reader = Self::create_reader(bytes, NEWEST_MINOR, false);
        let value = Self::read_with_layout(&mut reader, layout, T::decode)
            .map_err(ErrorMapper::map_codec)?;

        Self::verify_end(&reader).map_err(ErrorMapper::map_codec)?;

        Ok(value)
    }

    fn decode_with_validation<T: ValidatedDecode<Self>>(
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
        layout: &'static StringLayout,
    ) -> Result<T, Error> {
        let mut reader = Self::create_reader(body, minor, validates);
        let value = Self::read_with_layout(&mut reader, layout, |reader| {
            T::decode_with_validation(reader, validation)
        })
        .map_err(ErrorMapper::map_codec)?;

        Self::verify_end(&reader).map_err(ErrorMapper::map_codec)?;

        Ok(value)
    }

    fn decode_ref_with_validation<'a, T: BorrowDecode<'a, Self>>(
        body: &'a [u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<T, Error> {
        let mut reader = Self::create_reader(body, minor, validates);
        let value = T::decode_ref_with_validation(&mut reader, validation)
            .map_err(ErrorMapper::map_codec)?;

        Self::verify_end(&reader).map_err(ErrorMapper::map_codec)?;

        Ok(value)
    }

    fn transcode<T: Decode<Self> + Encode<Self>>(
        body: &[u8],
        frames: &mut BinaryWriter,
    ) -> Result<(), Error> {
        let mut reader = Self::create_reader(body, NEWEST_MINOR, false);
        let value = T::decode(&mut reader).map_err(ErrorMapper::map_codec)?;

        Self::verify_end(&reader).map_err(ErrorMapper::map_codec)?;

        Self::encode_into(&value, frames, &StringLayout::Utf8)
    }
}

impl<C: Codec> PayloadCodec for C {}
