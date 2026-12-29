use typecast_core::{Codec, StringLayout, ValidatedDecode, ValidatedEncode};

use super::ValueCodec;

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
    pub(crate) fn new<C: Codec>(
        start: &'static StringLayout,
        end: &'static StringLayout,
        item: &'static StringLayout,
        failure: &'static StringLayout,
    ) -> Self
    where
        S: ValidatedDecode<C> + ValidatedEncode<C>,
        E: ValidatedDecode<C> + ValidatedEncode<C>,
        I: ValidatedDecode<C> + ValidatedEncode<C>,
        F: ValidatedDecode<C> + ValidatedEncode<C>,
    {
        Self {
            start: ValueCodec::new::<C>(start),
            end: ValueCodec::new::<C>(end),
            item: ValueCodec::new::<C>(item),
            failure: ValueCodec::new::<C>(failure),
        }
    }
}
