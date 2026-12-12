/// Imported schema minors, indexed by importer minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportMinorMapping(pub &'static [u16]);

impl ImportMinorMapping {
    #[must_use]
    pub const fn resolve(&self, minor: u16) -> u16 {
        let index = minor as usize;

        if index < self.0.len() {
            self.0[index]
        } else if let [.., last] = self.0 {
            *last
        } else {
            minor
        }
    }
}
