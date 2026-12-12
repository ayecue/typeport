const BYTES: usize = 256;

/// A string pattern compiled into per-byte transition tables: `base[state] + class` is the slot of a transition in
/// `next`, valid when `owner[slot]` is `state`.
#[doc(hidden)]
#[derive(Debug)]
pub struct Pattern {
    pub classes: [u8; BYTES],
    pub start: u16,
    pub base: &'static [u32],
    pub next: &'static [u16],
    pub owner: &'static [u16],
    pub acceptance: &'static [bool],
}

impl Pattern {
    #[must_use]
    pub fn matches(&self, bytes: &[u8]) -> bool {
        let mut state = self.start;

        for &byte in bytes {
            let slot = self.base[usize::from(state)] as usize
                + usize::from(self.classes[usize::from(byte)]);

            if self.owner.get(slot) != Some(&state) {
                return false;
            }

            state = self.next[slot];
        }

        self.acceptance[usize::from(state)]
    }
}
