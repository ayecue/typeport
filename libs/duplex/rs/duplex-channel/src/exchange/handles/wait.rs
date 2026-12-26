use crate::exchange::handles::ExchangeRef;

pub(in crate::exchange::handles) struct OutputWait<'a>(&'a ExchangeRef);

impl<'a> OutputWait<'a> {
    pub(in crate::exchange::handles) fn new(reference: &'a ExchangeRef) -> Self {
        Self(reference)
    }
}

impl Drop for OutputWait<'_> {
    fn drop(&mut self) {
        self.0
            .run_output(|channel, id| channel.cancel_write_wait(id));
    }
}
