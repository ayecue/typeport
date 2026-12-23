use typecast_binary::BinaryWriter;
use typecast_core::{
    BorrowDecode, Codec, CodecError, CodecFailure, Decode, Encode, NEWEST_MINOR, StringLayout,
    ValidatedDecode, ValidatedEncode,
};
use typedef_core::{Validation, ValidationError};

use crate::channel::{IncomingExchange, OutgoingExchange};
use crate::dispatch::ResponderOf;
use crate::error::{DecodeFailure, EncodeFailure, Error};
use crate::protocol::{Exchange, ExchangeCodec, Message, NotificationMessage, Protocol};

type HandleOf<M> = <<M as Message>::Exchange as Exchange>::Handle;

pub(crate) trait PayloadCodec: Codec {
    fn encode_into<T: Encode<Self> + ?Sized>(
        value: &T,
        frames: &mut BinaryWriter,
        layout: &'static StringLayout,
    ) -> Result<(), Error> {
        let mut writer = Self::create_writer(frames.replace_bytes(Vec::new()), frames.minor());
        let result = Self::write_with_layout(&mut writer, layout, |writer| value.encode(writer));

        frames.replace_bytes(Self::into_bytes(writer));

        result.map_err(Error::from_codec_error)
    }

    fn encode_to_bytes<T: Encode<Self> + ?Sized>(
        value: &T,
        layout: &'static StringLayout,
    ) -> Result<Vec<u8>, Error> {
        if matches!(layout, StringLayout::Utf8) {
            return Self::to_bytes(value).map_err(Error::from_codec_error);
        }
        let mut writer = Self::create_writer(Vec::new(), NEWEST_MINOR);
        Self::write_with_layout(&mut writer, layout, |writer| value.encode(writer))
            .map_err(Error::from_codec_error)?;
        Ok(Self::into_bytes(writer))
    }

    fn decode_handshake<T: Decode<Self>>(
        bytes: &[u8],
        layout: &'static StringLayout,
    ) -> Result<T, Error> {
        if matches!(layout, StringLayout::Utf8) {
            return Self::from_bytes(bytes).map_err(Error::from_codec_error);
        }
        let mut reader = Self::create_reader(bytes, NEWEST_MINOR, false);
        let value = Self::read_with_layout(&mut reader, layout, T::decode)
            .map_err(Error::from_codec_error)?;
        Self::verify_end(&reader).map_err(Error::from_codec_error)?;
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
        .map_err(Error::from_codec_error)?;

        Self::verify_end(&reader).map_err(Error::from_codec_error)?;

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
            .map_err(Error::from_codec_error)?;

        Self::verify_end(&reader).map_err(Error::from_codec_error)?;

        Ok(value)
    }

    fn transcode<T: Decode<Self> + Encode<Self>>(
        body: &[u8],
        frames: &mut BinaryWriter,
    ) -> Result<(), Error> {
        let mut reader = Self::create_reader(body, NEWEST_MINOR, false);
        let value = T::decode(&mut reader).map_err(Error::from_codec_error)?;

        Self::verify_end(&reader).map_err(Error::from_codec_error)?;

        Self::encode_into(&value, frames, &StringLayout::Utf8)
    }
}

impl<C: Codec> PayloadCodec for C {}

type DecodeValue<T> = fn(&[u8], u16, bool, &Validation, &'static StringLayout) -> Result<T, Error>;

pub(crate) struct ValueCodec<T> {
    layout: &'static StringLayout,
    validate: fn(&T, &Validation) -> Result<(), ValidationError>,
    encode_into: fn(&T, &mut BinaryWriter, &'static StringLayout) -> Result<(), Error>,
    encode_to_bytes: fn(&T, &'static StringLayout) -> Result<Vec<u8>, Error>,
    decode: DecodeValue<T>,
}

impl<T> Clone for ValueCodec<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ValueCodec<T> {}

impl<T> ValueCodec<T> {
    pub(crate) fn new<C: Codec>(layout: &'static StringLayout) -> Self
    where
        T: ValidatedDecode<C> + ValidatedEncode<C>,
    {
        Self {
            layout,
            validate: T::validate,
            encode_into: C::encode_into::<T>,
            encode_to_bytes: C::encode_to_bytes::<T>,
            decode: C::decode_with_validation::<T>,
        }
    }

    pub(crate) fn decode(
        self,
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<T, Error> {
        (self.decode)(body, minor, validates, validation, self.layout)
    }

    pub(crate) fn encode_payload(self, value: &T) -> CodecPayload<'_, T> {
        CodecPayload { value, codec: self }
    }
}

pub(crate) struct StreamCodec<S, E, I, F> {
    pub(crate) start: ValueCodec<S>,
    pub(crate) end: ValueCodec<E>,
    pub(crate) item: ValueCodec<I>,
    pub(crate) failure: ValueCodec<F>,
}

impl<S, E, I, F> Clone for StreamCodec<S, E, I, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, E, I, F> Copy for StreamCodec<S, E, I, F> {}

impl<S, E, I, F> StreamCodec<S, E, I, F> {
    pub(crate) fn new<C: Codec, M: Message>() -> Self
    where
        S: ValidatedDecode<C> + ValidatedEncode<C>,
        E: ValidatedDecode<C> + ValidatedEncode<C>,
        I: ValidatedDecode<C> + ValidatedEncode<C>,
        F: ValidatedDecode<C> + ValidatedEncode<C>,
    {
        Self {
            start: ValueCodec::new::<C>(M::RESPONSE_START_LAYOUT),
            end: ValueCodec::new::<C>(M::RESPONSE_END_LAYOUT),
            item: ValueCodec::new::<C>(M::RESPONSE_ITEM_LAYOUT),
            failure: ValueCodec::new::<C>(M::FAILURE_LAYOUT),
        }
    }
}

pub(crate) trait Payload {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError>;

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error>;

    /// Encodes at the newest minor.
    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error>;
}

pub(crate) struct CodecPayload<'a, T> {
    value: &'a T,
    codec: ValueCodec<T>,
}

impl<T> Payload for CodecPayload<'_, T> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        (self.codec.validate)(self.value, validation)
    }

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        (self.codec.encode_into)(self.value, frames, self.codec.layout)
    }

    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error> {
        (self.codec.encode_to_bytes)(self.value, self.codec.layout)
    }
}

pub(crate) struct MessagePayload<'a, M, C> {
    message: &'a M,
    codec: std::marker::PhantomData<fn() -> C>,
}

impl<'a, M, C> MessagePayload<'a, M, C> {
    pub(crate) fn new(message: &'a M) -> Self {
        Self {
            message,
            codec: std::marker::PhantomData,
        }
    }
}

impl<C: Codec, M: OutboundMessage<C>> Payload for MessagePayload<'_, M, C> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.message.validate(validation)
    }

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        self.message.encode_into(frames)
    }

    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error> {
        self.message.encode_body()
    }
}

pub(crate) struct RawPayload<'a>(pub(crate) &'a [u8]);

impl Payload for RawPayload<'_> {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        Ok(())
    }

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        frames.write_raw(self.0);

        Ok(())
    }

    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error> {
        Ok(self.0.to_vec())
    }
}

#[doc(hidden)]
pub trait OutboundMessage<C: Codec>: Message {
    /// Encodes at the minor of `frames`.
    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error>;

    fn encode_body(&self) -> Result<Vec<u8>, Error>;

    fn transcode(body: &[u8], frames: &mut BinaryWriter) -> Result<(), Error>;

    fn create_handle(exchange: Option<OutgoingExchange>) -> HandleOf<Self>;
}

impl<C: Codec, M> OutboundMessage<C> for M
where
    M: Message + ValidatedEncode<C> + Decode<C>,
    M::Exchange: ExchangeCodec<C>,
{
    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        C::encode_into(self, frames, &StringLayout::Utf8)
    }

    fn encode_body(&self) -> Result<Vec<u8>, Error> {
        C::encode_to_bytes(self, &StringLayout::Utf8)
    }

    fn transcode(body: &[u8], frames: &mut BinaryWriter) -> Result<(), Error> {
        C::transcode::<M>(body, frames)
    }

    fn create_handle(exchange: Option<OutgoingExchange>) -> HandleOf<Self> {
        <M::Exchange as ExchangeCodec<C>>::create_handle::<M>(exchange)
    }
}

#[doc(hidden)]
pub trait InboundMessage<C: Codec>: Message + Sized {
    fn decode_body(
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<Self, Error>;

    fn create_responder(exchange: &IncomingExchange) -> ResponderOf<Self>;
}

impl<C: Codec, M> InboundMessage<C> for M
where
    M: Message + ValidatedDecode<C>,
    M::Exchange: ExchangeCodec<C>,
{
    fn decode_body(
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<Self, Error> {
        C::decode_with_validation(body, minor, validates, validation, &StringLayout::Utf8)
    }

    fn create_responder(exchange: &IncomingExchange) -> ResponderOf<Self> {
        <M::Exchange as ExchangeCodec<C>>::create_responder::<M>(exchange)
    }
}

#[doc(hidden)]
pub trait InboundNotification<C: Codec>: NotificationMessage {
    fn decode_ref<'a>(
        body: &'a [u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<Self::Ref<'a>, Error>;
}

impl<C: Codec, N> InboundNotification<C> for N
where
    N: NotificationMessage,
    for<'a> N::Ref<'a>: BorrowDecode<'a, C>,
{
    fn decode_ref<'a>(
        body: &'a [u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<Self::Ref<'a>, Error> {
        C::decode_ref_with_validation(body, minor, validates, validation)
    }
}

#[doc(hidden)]
pub trait ProtocolCodec<C: Codec>: Protocol {
    fn decode_open(bytes: &[u8]) -> Result<Self::Open, Error>;

    fn encode_ack(ack: &Self::Ack) -> Result<Vec<u8>, Error>;

    fn decode_ack(bytes: &[u8]) -> Result<Self::Ack, Error>;

    fn create_unit_ack() -> Result<Self::Ack, Error>;

    fn encode_refusal(refusal: &Self::Refusal) -> Result<Vec<u8>, Error>;

    fn decode_refusal(bytes: &[u8]) -> Result<Self::Refusal, Error>;
}

impl<C: Codec, Pr> ProtocolCodec<C> for Pr
where
    Pr: Protocol,
    Pr::Open: Decode<C>,
    Pr::Ack: Encode<C> + Decode<C>,
    Pr::Refusal: Encode<C> + Decode<C>,
    (): Encode<C>,
{
    fn decode_open(bytes: &[u8]) -> Result<Pr::Open, Error> {
        C::decode_handshake(bytes, Pr::OPEN_LAYOUT)
    }

    fn encode_ack(ack: &Pr::Ack) -> Result<Vec<u8>, Error> {
        C::encode_to_bytes(ack, Pr::ACK_LAYOUT)
    }

    fn decode_ack(bytes: &[u8]) -> Result<Pr::Ack, Error> {
        C::decode_handshake(bytes, Pr::ACK_LAYOUT)
    }

    fn create_unit_ack() -> Result<Pr::Ack, Error> {
        Self::decode_ack(&C::encode_to_bytes(&(), &StringLayout::Utf8)?)
    }

    fn encode_refusal(refusal: &Pr::Refusal) -> Result<Vec<u8>, Error> {
        C::encode_to_bytes(refusal, Pr::REFUSAL_LAYOUT)
    }

    fn decode_refusal(bytes: &[u8]) -> Result<Pr::Refusal, Error> {
        C::decode_handshake(bytes, Pr::REFUSAL_LAYOUT)
    }
}

pub(crate) struct HandshakeCodec<Pr: Protocol> {
    pub(crate) decode_open: fn(&[u8]) -> Result<Pr::Open, Error>,
    pub(crate) encode_ack: fn(&Pr::Ack) -> Result<Vec<u8>, Error>,
    pub(crate) decode_ack: fn(&[u8]) -> Result<Pr::Ack, Error>,
    pub(crate) create_unit_ack: fn() -> Result<Pr::Ack, Error>,
    pub(crate) encode_refusal: fn(&Pr::Refusal) -> Result<Vec<u8>, Error>,
    pub(crate) decode_refusal: fn(&[u8]) -> Result<Pr::Refusal, Error>,
}

impl<Pr: Protocol> Clone for HandshakeCodec<Pr> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Pr: Protocol> Copy for HandshakeCodec<Pr> {}

impl<Pr: Protocol> HandshakeCodec<Pr> {
    pub(crate) fn new<C: Codec>() -> Self
    where
        Pr: ProtocolCodec<C>,
    {
        Self {
            decode_open: <Pr as ProtocolCodec<C>>::decode_open,
            encode_ack: <Pr as ProtocolCodec<C>>::encode_ack,
            decode_ack: <Pr as ProtocolCodec<C>>::decode_ack,
            create_unit_ack: <Pr as ProtocolCodec<C>>::create_unit_ack,
            encode_refusal: <Pr as ProtocolCodec<C>>::encode_refusal,
            decode_refusal: <Pr as ProtocolCodec<C>>::decode_refusal,
        }
    }
}

impl Error {
    pub(crate) fn from_codec_error(error: impl CodecError) -> Self {
        match error.into_failure() {
            CodecFailure::Encode(message) => Self::Encode(EncodeFailure::Value(message)),
            CodecFailure::Unavailable => Self::Unavailable,
            CodecFailure::Decode(message) => Self::Decode(DecodeFailure::Value(message)),
            CodecFailure::Invalid(error) => error.into(),
        }
    }
}
