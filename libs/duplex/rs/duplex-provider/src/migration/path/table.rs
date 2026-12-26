use std::rc::Rc;

use duplex_core::{Peer, Protocol};

use super::MigrationPath;
use crate::ListenError;
use crate::migration::MigrationStep;

#[derive(Default)]
pub(crate) struct MigrationTable(Vec<Rc<dyn MigrationStep>>);
impl MigrationTable {
    pub(crate) fn add(&mut self, step: Rc<dyn MigrationStep>) {
        self.0.push(step);
    }

    pub(crate) fn validate<P: Peer>(&mut self) -> Result<(), ListenError> {
        self.0
            .sort_unstable_by_key(|step| step.older_version().major);
        if self
            .0
            .windows(2)
            .any(|pair| pair[0].older_version().major == pair[1].older_version().major)
        {
            return Err(ListenError::InvalidMigration("duplicate older major"));
        }

        let mut major = P::Protocol::VERSION.major;
        let mut peer = std::any::TypeId::of::<P>();

        for step in self.0.iter().rev() {
            let older = step.older_version().major;

            if step.channel() != P::Protocol::CHANNEL_ID
                || step.newer_channel() != P::Protocol::CHANNEL_ID
            {
                return Err(ListenError::InvalidMigration("channel mismatch"));
            }

            if older.checked_add(1) != Some(major) || step.newer_major() != major {
                return Err(ListenError::InvalidMigration(
                    "missing or non-adjacent major",
                ));
            }

            if peer != step.newer_peer() {
                return Err(ListenError::InvalidMigration("provider mismatch"));
            }

            peer = step.older_peer();
            major = older;
        }

        Ok(())
    }

    pub(crate) fn find_path(&self, major: u16) -> Option<MigrationPath> {
        let index = self
            .0
            .iter()
            .position(|step| step.older_version().major == major)?;

        MigrationPath::new(self.0[index..].to_vec())
    }

    pub(crate) fn collect_majors(&self, native: u16) -> Vec<u16> {
        self.0
            .iter()
            .map(|step| step.older_version().major)
            .chain([native])
            .collect()
    }
}
