use std::collections::VecDeque;

use crate::exchange::Event;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::stream::StreamPair;

pub(crate) struct Entry {
    pub(super) exchange_id: u32,
    pub(super) type_id: u32,
    pub(super) refs: u8,
    pub(super) flow: Flow,
    pub(super) streams: Option<Box<StreamPair>>,
    pub(super) pending_events: VecDeque<Event>,
}

impl Entry {
    pub(crate) fn new(type_id: u32, flow: Flow, streams: Option<Box<StreamPair>>) -> Self {
        Self {
            exchange_id: 0,
            type_id,
            refs: 0,
            flow,
            streams,
            pending_events: VecDeque::new(),
        }
    }

    pub(crate) fn with_refs(mut self, refs: u8) -> Self {
        self.refs = refs;

        self
    }

    pub(in crate::exchange::store) fn exchange_id(&self) -> u32 {
        self.exchange_id
    }

    pub(in crate::exchange::store) fn set_exchange_id(&mut self, exchange_id: u32) {
        self.exchange_id = exchange_id;
    }

    pub(in crate::exchange::store) fn type_id(&self) -> u32 {
        self.type_id
    }

    pub(in crate::exchange::store) fn add_refs(&mut self, refs: u8) {
        self.refs += refs;
    }

    pub(in crate::exchange::store) fn release_refs(&mut self, refs: u8) {
        self.refs = self.refs.saturating_sub(refs);
    }
}
