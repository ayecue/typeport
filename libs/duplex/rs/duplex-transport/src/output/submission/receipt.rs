use std::cell::RefCell;

use super::RecordSubmission;
use crate::definition::Role;
use crate::endpoint::EndpointTable;
use crate::keys::EndpointId;
use crate::lifecycle::Teardown;
use crate::output::ordered::OrderedStorage;

pub(super) struct Receipt {
    role: Role,
    channel: u32,
}

impl RecordSubmission {
    pub(in crate::output) fn has_receipts(&self) -> bool {
        !self.receipts.borrow().is_empty()
    }

    pub(in crate::output) fn complete(
        &self,
        storage: &RefCell<OrderedStorage>,
        endpoints: &EndpointTable,
        teardown: &mut Teardown,
    ) {
        if self.receipts.borrow().is_empty() {
            return;
        }

        let endpoints_to_notify = {
            let outboxes = storage.borrow();

            self.receipts
                .borrow_mut()
                .extract_if(.., |_, receipt| {
                    !outboxes.has_output(receipt.role, receipt.channel)
                })
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };

        for id in endpoints_to_notify {
            if let Some(endpoint) = endpoints.endpoint(id) {
                teardown.run(|| endpoint.complete_write());
                teardown.run(|| drop(endpoint));
            }
        }
    }

    pub(in crate::output) fn register_receipt(&self, id: EndpointId, role: Role, channel: u32) {
        self.receipts
            .borrow_mut()
            .insert(id, Receipt { role, channel });
    }

    pub(in crate::output) fn remove_receipt(&self, id: EndpointId) {
        self.receipts.borrow_mut().remove(&id);
    }
}
