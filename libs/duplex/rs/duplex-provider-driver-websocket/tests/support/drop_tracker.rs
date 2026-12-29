use std::marker::PhantomData;
use std::rc::Rc;

use tokio::sync::mpsc::UnboundedSender;

/// A `!Send` handle that reports when its connection releases it.
pub struct DropTracker {
    is_local: PhantomData<Rc<()>>,
    drops: UnboundedSender<()>,
}

impl DropTracker {
    pub fn new(drops: UnboundedSender<()>) -> Self {
        Self {
            is_local: PhantomData,
            drops,
        }
    }
}

impl Drop for DropTracker {
    fn drop(&mut self) {
        let _ = self.drops.send(());
    }
}
