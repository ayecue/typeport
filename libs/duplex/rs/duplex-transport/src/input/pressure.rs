use std::cell::Cell;

use crate::driver::Driver;

#[derive(Default)]
pub(crate) struct ReadPressure {
    pause_depth: Cell<usize>,
}

impl ReadPressure {
    pub(super) fn is_paused(&self) -> bool {
        self.pause_depth.get() != 0
    }

    pub(crate) fn pause<D: Driver>(&self, driver: &D) {
        let count = self.pause_depth.get();

        self.pause_depth.set(count + 1);
        if count == 0 {
            driver.pause();
        }
    }

    pub(crate) fn resume<D: Driver>(&self, driver: &D) {
        let count = self.pause_depth.get() - 1;

        self.pause_depth.set(count);
        if count == 0 {
            driver.resume();
        }
    }
}
