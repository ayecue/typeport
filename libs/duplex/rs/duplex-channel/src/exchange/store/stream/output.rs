use std::task::{Context, Poll, Waker};

use duplex_transport::Error;

#[derive(Default)]
pub(crate) struct OutputHandle {
    available: u32,
    is_open: bool,
    waker: Option<Waker>,
    error: Option<Error>,
}

impl OutputHandle {
    pub(crate) fn new(count: u32) -> Self {
        let mut handle = Self::default();

        let _ = handle.grant(count);

        handle
    }

    pub(crate) fn grant(&mut self, count: u32) -> Option<Waker> {
        self.available = self.available.saturating_add(count);
        self.is_open |= count > 0;

        self.waker.take()
    }

    pub(crate) fn fail(&mut self, error: Error) -> Option<Waker> {
        self.error.get_or_insert(error);

        self.waker.take()
    }

    pub(in crate::exchange::store) fn error(&self) -> Option<&Error> {
        self.error.as_ref()
    }

    pub(crate) fn poll_take(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        let ready = self.poll_available(context);

        if let Poll::Ready(Ok(())) = ready {
            self.available -= 1;
        }

        ready
    }

    pub(crate) fn poll_available(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        if let Some(error) = &self.error {
            return Poll::Ready(Err(error.clone()));
        }

        if self.available == 0 {
            self.waker = Some(context.waker().clone());

            return Poll::Pending;
        }

        Poll::Ready(Ok(()))
    }

    pub(crate) fn poll_open(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        if let Some(error) = &self.error {
            return Poll::Ready(Err(error.clone()));
        }

        if !self.is_open {
            self.waker = Some(context.waker().clone());

            return Poll::Pending;
        }

        Poll::Ready(Ok(()))
    }

    pub(crate) fn take_all(&mut self) -> Result<u32, Error> {
        match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(std::mem::take(&mut self.available)),
        }
    }

    pub(crate) fn release(&mut self, count: u32) {
        self.available = self.available.saturating_add(count);
    }

    pub(crate) fn awaits_credit(&self) -> bool {
        self.available == 0 && self.error.is_none() && self.waker.is_some()
    }
}
