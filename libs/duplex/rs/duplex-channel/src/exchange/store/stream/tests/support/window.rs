use super::*;

pub struct WindowProbe;

impl WindowProbe {
    pub fn collect_grants(
        window: &mut ReceiveWindow,
        item_count: u32,
        bytes_each: u32,
    ) -> Vec<u32> {
        let mut grants: Vec<u32> = window.start().into_iter().collect();

        for _ in 0..item_count {
            window.record_receipt(bytes_each);
            grants.extend(window.consume_item());
        }

        grants
    }
}
