use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use duplex_core::definition::FrameKind;
use duplex_transport::frame::Rejection;

use super::DeferrableFrame;
use super::credits::CreditTable;
use crate::keys::EntryId;

/// Open exchanges bound the number of credits and cancellations. Rejections outlive their exchange,
/// so they need a limit.
#[derive(Default)]
struct DeferredQueue {
    credits: CreditTable,
    cancellations: VecDeque<(EntryId, u32)>,
    rejections: VecDeque<(u32, Rejection)>,
}

impl DeferredQueue {
    fn is_empty(&self) -> bool {
        self.credits.is_empty() && self.cancellations.is_empty() && self.rejections.is_empty()
    }
}

#[derive(Default)]
pub(in crate::channel) struct ExchangeFrameQueue {
    queue: RefCell<DeferredQueue>,
    has_items: Cell<bool>,
}

impl ExchangeFrameQueue {
    pub(in crate::channel) fn is_empty(&self) -> bool {
        !self.has_items.get()
    }

    pub(in crate::channel) fn push(&self, frame: DeferrableFrame, rejection_limit: usize) -> bool {
        let mut queue = self.queue.borrow_mut();

        match frame {
            DeferrableFrame::Credit { target, count } => queue.credits.add(target, count),
            DeferrableFrame::Cancel { id, exchange_id } => {
                queue.cancellations.push_back((id, exchange_id));
            }
            DeferrableFrame::Rejection {
                exchange_id,
                rejection,
            } => {
                if queue.rejections.len() >= rejection_limit {
                    return false;
                }

                queue.rejections.push_back((exchange_id, rejection));
            }
        }

        self.has_items.set(true);

        true
    }

    pub(in crate::channel) fn pop(&self) -> Option<DeferrableFrame> {
        if !self.has_items.get() {
            return None;
        }

        let mut queue = self.queue.borrow_mut();
        let frame = if let Some((target, count)) = queue.credits.pop_first() {
            Some(DeferrableFrame::Credit { target, count })
        } else if let Some((id, exchange_id)) = queue.cancellations.pop_front() {
            Some(DeferrableFrame::Cancel { id, exchange_id })
        } else {
            queue
                .rejections
                .pop_front()
                .map(|(exchange_id, rejection)| DeferrableFrame::Rejection {
                    exchange_id,
                    rejection,
                })
        };

        self.has_items.set(!queue.is_empty());

        frame
    }

    pub(in crate::channel) fn discard_credit(&self, kind: FrameKind, exchange_id: u32) {
        if !self.has_items.get() {
            return;
        }

        let mut queue = self.queue.borrow_mut();

        queue.credits.discard(kind, exchange_id);
        self.has_items.set(!queue.is_empty());
    }

    pub(in crate::channel) fn clear(&self) {
        if !self.has_items.replace(false) {
            return;
        }

        let mut queue = self.queue.borrow_mut();

        queue.credits.clear();
        queue.cancellations.clear();
        queue.rejections.clear();
    }
}
