use std::fmt::Debug;

use duplex_transport::Error;

use crate::codec::{Body, ValueCodec};
use crate::exchange::Event;

pub(in crate::exchange::handles::read) enum FinalEvent {
    End(Body),
    Failure(Body),
    Error(Error),
}

impl FinalEvent {
    pub(in crate::exchange::handles::read) fn from_event(event: Event) -> Option<Self> {
        match event {
            Event::End(body) => Some(Self::End(body)),
            Event::Failure(body) => Some(Self::Failure(body)),
            Event::Error(error) => Some(Self::Error(error)),
            Event::Start(_) | Event::Item(_) => None,
        }
    }

    pub(in crate::exchange::handles::read) fn read<V, F: Debug>(
        &self,
        value: ValueCodec<V>,
        failure: ValueCodec<F>,
    ) -> Result<V, Error<F>> {
        match (self, self.read_failure(failure)) {
            (_, Some(failure)) => Err(failure),
            (Self::End(body), None) => body.decode(value).map_err(Error::cast_failure),
            _ => unreachable!("only an end is no failure"),
        }
    }

    pub(in crate::exchange::handles::read) fn read_failure<F: Debug>(
        &self,
        codec: ValueCodec<F>,
    ) -> Option<Error<F>> {
        match self {
            Self::End(_) => None,
            Self::Failure(body) => Some(match body.decode(codec) {
                Ok(failure) => Error::Failure(failure),
                Err(error) => error.cast_failure(),
            }),
            Self::Error(error) => Some(error.clone().cast_failure()),
        }
    }
}
