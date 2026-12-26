#[derive(Default)]
pub(super) struct LocalIds {
    next: u32,
    vacant: Vec<u32>,
}

impl LocalIds {
    pub(super) fn take(&mut self) -> u32 {
        self.vacant.pop().unwrap_or_else(|| {
            let id = self.next;

            self.next += 1;

            id
        })
    }

    pub(super) fn release(&mut self, id: u32) {
        self.vacant.push(id);
    }
}
