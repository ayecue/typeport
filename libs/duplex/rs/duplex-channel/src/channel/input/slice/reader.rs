use std::rc::Rc;

use duplex_core::Peer;
use duplex_transport::Driver;
use duplex_transport::endpoint::{EndpointTransport, Inbound};
use duplex_transport::frame::{CORE_MAJOR, Frame, FrameReader};

use crate::channel::context::ExchangeContext;
use crate::channel::input::{FrameLimits, InputHandler, SegmentInput, SessionInput};
use crate::channel::output::RejectionSender;
use crate::channel::router::HandlerTable;
use crate::codec::BodyBuffer;

pub(in crate::channel) struct SliceInput<'a, P: Peer, D: Driver> {
    pub(super) exchange: ExchangeContext<'a, P, D>,
    pub(super) transport: &'a EndpointTransport<D>,
    pub(super) input: &'a SessionInput,
    pub(super) handlers: &'a HandlerTable<P>,
    pub(super) callbacks: InputHandler<'a>,
}

impl<'a, P: Peer, D: Driver> SliceInput<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        transport: &'a EndpointTransport<D>,
        input: &'a SessionInput,
        handlers: &'a HandlerTable<P>,
        callbacks: InputHandler<'a>,
    ) -> Self {
        Self {
            exchange,
            transport,
            input,
            handlers,
            callbacks,
        }
    }

    pub(in crate::channel) fn read_slice(&self, inbound: Inbound<'_>) {
        let matches_core_major = inbound.core == CORE_MAJOR;
        let mut active = false;
        let mut frames = FrameReader::new(inbound.batch, inbound.frames).with_core(inbound.core);
        let batch = BodyBuffer::Batch(Rc::clone(inbound.batch));

        while let Some(frame) = frames.next() {
            if self.transport.reason().is_some() {
                break;
            }

            let Ok(frame) = frame else {
                self.transport.reject_slice();

                return;
            };

            if let Frame::Fragment { ends, bytes } = frame {
                if self.input.controls.is_closing() && inbound.connection.is_some() {
                    continue;
                }

                self.receive_fragment(
                    inbound.connection,
                    inbound.core,
                    &inbound.batch[bytes],
                    ends,
                );
                continue;
            }

            if matches_core_major
                && frames.last_length() > self.exchange.settings.max_message
                && !matches!(frame, Frame::Control(_))
            {
                let (kind, id) = frame.kind_and_id();

                self.frame_limits()
                    .refuse_over_limit(inbound.connection, kind, id);
                continue;
            }

            if !matches_core_major
                && !matches!(&frame, Frame::Control(control) if control.is_stable())
            {
                continue;
            }

            self.route(
                inbound.connection,
                inbound.core,
                frame,
                &batch,
                &mut active,
                None,
            );
        }
    }

    pub(super) fn rejection_sender(&self) -> RejectionSender<'_, P, D> {
        RejectionSender::new(self.exchange, self.callbacks.close)
    }

    pub(super) fn frame_limits(&self) -> FrameLimits<'_, P, D> {
        FrameLimits::new(self.exchange, self.transport, self.callbacks.close)
    }

    pub(super) fn segment_input(&self) -> SegmentInput<'_, P, D> {
        SegmentInput::new(self.exchange, self.transport, self.callbacks.close)
    }
}
