use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_strategy::{
    BindingId, Delivery, DeliveryError, DeliverySubmission, FrameId, FrameStorage, Selection,
    Strategy,
};

#[derive(Default)]
pub struct ManualExpiry {
    pending: Option<FrameId>,
    ready: bool,
    advances: Vec<Duration>,
}

impl Strategy for ManualExpiry {
    type Options = ();
    type Stats = (Vec<Duration>, bool);

    fn bind(&mut self, _: BindingId, (): ()) -> Result<usize, DeliveryError> {
        Ok(80)
    }

    fn stats(&self) -> Self::Stats {
        (self.advances.clone(), self.pending.is_some())
    }
}

impl Delivery for ManualExpiry {
    fn submit(
        &mut self,
        _: DeliverySubmission,
        capacity: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        self.pending = Some(capacity.store(self.pending)?);

        Ok(())
    }

    fn deadline(&self) -> Option<Duration> {
        Some(Duration::from_millis(5))
    }

    fn advance(&mut self, now: Duration, discard: &mut dyn FnMut(FrameId)) {
        self.advances.push(now);
        if now >= Duration::from_millis(100)
            && let Some(id) = self.pending.take()
        {
            discard(id);
        }
    }

    fn is_ready(&self) -> bool {
        self.ready && self.pending.is_some()
    }

    fn flush(&mut self, _: BindingId) {
        self.ready = true;
    }

    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        self.pending
            .take_if(|id| include(*id) == Selection::Accepted);
    }

    fn invalidate(&mut self, _: BindingId, _: u32) -> Option<FrameId> {
        self.pending.take()
    }

    fn release(&mut self, _: BindingId) {
        self.pending = None;
    }
}

#[derive(Default)]
pub struct FirstValue {
    candidate: Option<(BindingId, u32, FrameId)>,
    commit_count: usize,
    skip_selection: bool,
    deadline: Option<Duration>,
    on_advance: Option<StrategyHook>,
}

impl FirstValue {
    pub fn with_advance(mut self, callback: impl FnMut() + 'static) -> Self {
        self.on_advance = Some(Box::new(callback));

        self
    }

    pub fn with_deadline(deadline: Duration) -> Self {
        Self {
            deadline: Some(deadline),
            ..Self::default()
        }
    }

    pub fn until_flush() -> Self {
        Self {
            skip_selection: true,
            ..Self::default()
        }
    }
}

impl Strategy for FirstValue {
    type Options = usize;
    type Stats = (usize, Option<FrameId>);

    fn bind(&mut self, _: BindingId, limit: usize) -> Result<usize, DeliveryError> {
        Ok(limit)
    }

    fn stats(&self) -> Self::Stats {
        (self.commit_count, self.candidate.map(|(_, _, id)| id))
    }
}

impl Delivery for FirstValue {
    fn advance(&mut self, _: Duration, _: &mut dyn FnMut(FrameId)) {
        if let Some(callback) = &mut self.on_advance {
            callback();
        }
    }

    fn deadline(&self) -> Option<Duration> {
        self.deadline
    }

    fn submit(
        &mut self,
        submission: DeliverySubmission,
        capacity: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        if self.candidate.is_some() {
            return Err(DeliveryError::Overload);
        }

        self.candidate = Some((submission.binding, submission.key, capacity.store(None)?));

        Ok(())
    }

    fn is_ready(&self) -> bool {
        self.candidate.is_some()
    }

    fn flush(&mut self, _: BindingId) {
        self.skip_selection = false;
    }

    fn invalidate(&mut self, binding: BindingId, key: u32) -> Option<FrameId> {
        self.candidate
            .take_if(|(b, k, _)| *b == binding && *k == key)
            .map(|(_, _, id)| id)
    }

    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        if self.skip_selection {
            return;
        }

        if let Some((_, _, id)) = self.candidate
            && include(id) == Selection::Accepted
        {
            self.candidate = None;
            self.commit_count += 1;
        }
    }

    fn release(&mut self, binding: BindingId) {
        self.candidate.take_if(|(b, _, _)| *b == binding);
    }
}

pub struct ForeignReplacement(pub FrameId);

impl Strategy for ForeignReplacement {
    type Options = ();
    type Stats = ();

    fn bind(&mut self, _: BindingId, (): ()) -> Result<usize, DeliveryError> {
        Ok(80)
    }

    fn stats(&self) {}
}

impl Delivery for ForeignReplacement {
    fn submit(
        &mut self,
        _: DeliverySubmission,
        capacity: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        capacity.store(Some(self.0))?;

        Ok(())
    }

    fn is_ready(&self) -> bool {
        false
    }

    fn flush(&mut self, _: BindingId) {}

    fn invalidate(&mut self, _: BindingId, _: u32) -> Option<FrameId> {
        Some(self.0)
    }

    fn select(&mut self, _: &mut dyn FnMut(FrameId) -> Selection) {}

    fn release(&mut self, _: BindingId) {}
}

type StrategyHook = Box<dyn FnMut()>;

#[derive(Default)]
pub struct ReentrantStrategy {
    candidate: Option<(BindingId, u32, FrameId)>,
    ready: bool,
    on_validate: Option<Box<dyn Fn()>>,
    on_stats: Option<Box<dyn Fn()>>,
    on_invalidate: Option<StrategyHook>,
    on_bind: Option<StrategyHook>,
    on_submit: Option<StrategyHook>,
    on_select: Option<StrategyHook>,
    on_release: Option<StrategyHook>,
    accept_on_select: bool,
    release_log: Rc<RefCell<Vec<BindingId>>>,
}

impl ReentrantStrategy {
    pub fn with_validate(mut self, hook: impl Fn() + 'static) -> Self {
        self.on_validate = Some(Box::new(hook));

        self
    }

    pub fn with_stats(mut self, hook: impl Fn() + 'static) -> Self {
        self.on_stats = Some(Box::new(hook));

        self
    }

    pub fn with_invalidate(mut self, hook: impl FnMut() + 'static) -> Self {
        self.on_invalidate = Some(Box::new(hook));

        self
    }

    pub fn new(release_log: Rc<RefCell<Vec<BindingId>>>) -> Self {
        Self {
            accept_on_select: true,
            release_log,
            ..Self::default()
        }
    }

    pub fn with_bind(mut self, hook: impl FnMut() + 'static) -> Self {
        self.on_bind = Some(Box::new(hook));

        self
    }

    pub fn with_submit(mut self, hook: impl FnMut() + 'static) -> Self {
        self.on_submit = Some(Box::new(hook));

        self
    }

    pub fn with_select(mut self, accept: bool, hook: impl FnMut() + 'static) -> Self {
        self.accept_on_select = accept;
        self.on_select = Some(Box::new(hook));

        self
    }

    pub fn with_release(mut self, hook: impl FnMut() + 'static) -> Self {
        self.on_release = Some(Box::new(hook));

        self
    }
}

impl Strategy for ReentrantStrategy {
    type Options = ();
    type Stats = Option<FrameId>;

    fn validate(&self) -> Result<(), DeliveryError> {
        if let Some(hook) = &self.on_validate {
            hook();
        }

        Ok(())
    }

    fn bind(&mut self, _: BindingId, (): ()) -> Result<usize, DeliveryError> {
        if let Some(hook) = &mut self.on_bind {
            hook();
        }

        Ok(128)
    }

    fn stats(&self) -> Self::Stats {
        if let Some(hook) = &self.on_stats {
            hook();
        }

        self.candidate.map(|(_, _, id)| id)
    }
}

impl Delivery for ReentrantStrategy {
    fn submit(
        &mut self,
        submission: DeliverySubmission,
        capacity: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        let id = capacity.store(None)?;

        self.candidate = Some((submission.binding, submission.key, id));
        self.ready = true;
        if let Some(hook) = &mut self.on_submit {
            hook();
        }

        Ok(())
    }

    fn is_ready(&self) -> bool {
        self.ready && self.candidate.is_some()
    }

    fn flush(&mut self, _: BindingId) {
        self.ready = true;
    }

    fn invalidate(&mut self, binding: BindingId, key: u32) -> Option<FrameId> {
        if let Some(hook) = &mut self.on_invalidate {
            hook();
        }

        self.candidate
            .take_if(|(b, k, _)| *b == binding && *k == key)
            .map(|(_, _, id)| id)
    }

    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        if let Some((_, _, id)) = self.candidate {
            if self.accept_on_select && include(id) == Selection::Accepted {
                self.candidate = None;
                self.ready = false;
            }

            if let Some(hook) = &mut self.on_select {
                hook();
            }
        }
    }

    fn release(&mut self, binding: BindingId) {
        self.release_log.borrow_mut().push(binding);
        self.candidate.take_if(|(b, _, _)| *b == binding);
        if let Some(hook) = &mut self.on_release {
            hook();
        }
    }
}
