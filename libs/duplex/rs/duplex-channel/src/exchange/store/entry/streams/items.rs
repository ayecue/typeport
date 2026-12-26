use crate::exchange::store::entry::Entry;
use crate::exchange::store::stream::StreamPair;

impl Entry {
    pub(in crate::exchange::store) fn streams_mut(&mut self) -> Option<&mut StreamPair> {
        self.streams.as_deref_mut()
    }

    pub(in crate::exchange::store) fn count_items(&self, stream: usize) -> u32 {
        self.streams
            .as_ref()
            .map_or(0, |streams| streams.items[stream])
    }

    pub(in crate::exchange::store) fn count_item(&mut self, stream: usize) -> u32 {
        self.streams.as_mut().map_or(0, |streams| {
            streams.items[stream] += 1;

            streams.items[stream]
        })
    }
}
