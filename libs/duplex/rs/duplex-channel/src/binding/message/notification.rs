use duplex_core::NotificationMessage;
use duplex_transport::Error;
use typecast_core::{BorrowDecode, Codec};
use typedef_core::Validation;

use crate::codec::PayloadCodec;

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
