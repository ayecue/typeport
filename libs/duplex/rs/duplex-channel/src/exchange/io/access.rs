use super::{ExchangeInput, ExchangeLifetime, ExchangeOutput, ResponseOutput};

pub(crate) trait ExchangeIo:
    ExchangeLifetime + ExchangeInput + ExchangeOutput + ResponseOutput
{
}

impl<T: ExchangeLifetime + ExchangeInput + ExchangeOutput + ResponseOutput> ExchangeIo for T {}
