use std::cell::{Cell, RefCell};

use duplex_core::definition::FrameKind;
use duplex_transport::endpoint::FragmentMark;
use duplex_transport::frame::{Control, FrameHead};
use typecast_stream::{ChunkAssembler, ChunkOutcome};

#[derive(Default)]
pub(in crate::channel) struct FragmentInput {
    fragments: RefCell<ChunkAssembler>,
    handshake_fragments: RefCell<Option<Box<ChunkAssembler>>>,
    mark: Cell<Option<FragmentMark>>,
}

pub(in crate::channel) struct FragmentResult {
    pub(in crate::channel) outcome: ChunkOutcome,
    pub(in crate::channel) is_notification: bool,
    pub(in crate::channel) refusal_head: Option<FrameHead>,
}

impl FragmentInput {
    pub(in crate::channel) fn set_mark(&self, mark: FragmentMark) {
        self.mark.set(Some(mark));
    }

    pub(in crate::channel) fn take_mark(&self) -> Option<FragmentMark> {
        self.mark.take()
    }

    pub(in crate::channel) fn add_handshake(&self, bytes: &[u8], ends: bool) -> FragmentResult {
        // A repeated Open uses route zero even while the active route is assembling a message.
        let outcome = self
            .handshake_fragments
            .borrow_mut()
            .get_or_insert_default()
            .add(bytes, ends, |first| {
                let head = FrameHead::read(first)?;

                head.length.filter(|_| Control::is_control(head.kind))
            });

        FragmentResult {
            outcome,
            is_notification: false,
            refusal_head: None,
        }
    }

    pub(in crate::channel) fn add_data(
        &self,
        bytes: &[u8],
        ends: bool,
        max_message: usize,
    ) -> FragmentResult {
        let mut refusal_head = None;
        let mut is_notification = false;
        let outcome = self.fragments.borrow_mut().add(bytes, ends, |first| {
            let head = FrameHead::read(first)?;
            let length = head
                .length
                .filter(|&length| length <= max_message || Control::is_control(head.kind));

            if length.is_some() {
                is_notification = head.kind == FrameKind::Message && head.id.is_none();
            } else {
                refusal_head = Some(head);
            }

            length
        });

        FragmentResult {
            outcome,
            is_notification,
            refusal_head,
        }
    }

    pub(in crate::channel) fn clear_data(&self) {
        self.fragments.borrow_mut().clear();
    }

    pub(in crate::channel) fn clear_all(&self) -> Option<FragmentMark> {
        self.fragments.borrow_mut().clear();
        self.handshake_fragments.take();

        self.take_mark()
    }
}
