use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::{Clock, Sleep};

#[derive(Clone, Default)]
pub struct ManualClock(Rc<State>);

#[derive(Default)]
struct State {
    now: Cell<Duration>,
    scheduled_tasks: RefCell<Vec<ScheduledTask>>,
    sleep_mode: SleepMode,
}

#[derive(Default, Clone, Copy)]
enum SleepMode {
    #[default]
    Wait,
    End,
    Skip,
}

struct ScheduledTask {
    deadline: Duration,
    active: Rc<Cell<bool>>,
    task: Box<dyn FnOnce()>,
}

pub struct ManualTimer(Rc<Cell<bool>>);

impl Drop for ManualTimer {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl ManualClock {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn new_constant() -> Self {
        Self::with_sleep_mode(SleepMode::End)
    }

    #[must_use]
    pub fn advance_on_sleep() -> Self {
        Self::with_sleep_mode(SleepMode::Skip)
    }

    fn with_sleep_mode(sleep_mode: SleepMode) -> Self {
        Self(Rc::new(State {
            sleep_mode,
            ..State::default()
        }))
    }

    #[must_use]
    pub fn create_idle_timer() -> ManualTimer {
        ManualTimer(Rc::new(Cell::new(false)))
    }

    pub fn schedule_timeout(&self, delay: Duration, task: Box<dyn FnOnce()>) -> ManualTimer {
        let active = Rc::new(Cell::new(true));

        self.0.scheduled_tasks.borrow_mut().push(ScheduledTask {
            deadline: self.0.now.get() + delay,
            active: Rc::clone(&active),
            task,
        });

        ManualTimer(active)
    }

    pub fn advance(&self, duration: Duration) {
        let target_time = self.0.now.get() + duration;

        loop {
            let next = {
                let mut tasks = self.0.scheduled_tasks.borrow_mut();

                tasks.retain(|task| task.active.get());

                tasks
                    .iter()
                    .enumerate()
                    .filter(|(_, task)| task.deadline <= target_time)
                    .min_by_key(|(_, task)| task.deadline)
                    .map(|(index, _)| index)
                    .map(|index| tasks.remove(index))
            };
            let Some(entry) = next else {
                break;
            };

            self.0.now.set(self.0.now.get().max(entry.deadline));
            (entry.task)();
        }

        self.0.now.set(target_time);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Duration {
        self.0.now.get()
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        match self.0.sleep_mode {
            SleepMode::Wait => Sleep::from_timer(|fire| self.schedule_timeout(delay, fire)),
            SleepMode::End => Sleep::ready(),
            SleepMode::Skip => {
                self.advance(delay);

                Sleep::ready()
            }
        }
    }
}
