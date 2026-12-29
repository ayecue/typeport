use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

type PanicPayload = Box<dyn Any + Send>;

/// Runs every step even when user code in an earlier one panics, then resumes the first panic.
#[derive(Default)]
pub struct Teardown {
    first_panic: Option<PanicPayload>,
}

impl Teardown {
    pub fn run(&mut self, step: impl FnOnce()) {
        if let Err(payload) = catch_unwind(AssertUnwindSafe(step)) {
            self.record(payload);
        }
    }

    /// Adds the panic of steps that ran after the ones recorded here.
    pub fn absorb(&mut self, later: Self) {
        if let Some(payload) = later.first_panic {
            self.record(payload);
        }
    }

    fn record(&mut self, payload: PanicPayload) {
        if self.first_panic.is_none() {
            self.first_panic = Some(payload);
        } else {
            Self::discard(payload);
        }
    }

    pub fn finish(self) {
        let Some(payload) = self.first_panic else {
            return;
        };

        // Resuming a second panic from a destructor during unwinding would abort the process.
        if std::thread::panicking() {
            Self::discard(payload);
        } else {
            resume_unwind(payload);
        }
    }

    fn discard(payload: PanicPayload) {
        // The payload can come from `panic_any` and panic in its own destructor.
        if let Err(next) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
            std::mem::forget(next);
        }
    }
}
