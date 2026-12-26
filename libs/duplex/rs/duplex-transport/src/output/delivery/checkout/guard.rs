use std::cell::Cell;

pub(in crate::output::delivery) struct CallbackGuard<'a> {
    flag: &'a Cell<bool>,
}

impl<'a> CallbackGuard<'a> {
    pub(in crate::output::delivery) fn enter(flag: &'a Cell<bool>) -> Self {
        flag.set(true);

        Self { flag }
    }
}

impl Drop for CallbackGuard<'_> {
    fn drop(&mut self) {
        self.flag.set(false);
    }
}
