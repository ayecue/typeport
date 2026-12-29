use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use duplex_core::{Peer, Protocol};

use super::MigrationPath;
use crate::ListenError;
use crate::migration::{MigrationStep, MigrationStepFactory, SharedStepFactory};

#[derive(Default)]
pub(crate) struct MigrationTable(Vec<Rc<dyn MigrationStepFactory>>);

impl MigrationTable {
    pub(crate) fn add(&mut self, step: Rc<dyn MigrationStep>) {
        self.0.push(Rc::new(SharedStepFactory::new(step)));
    }

    pub(crate) fn add_factory(&mut self, factory: Rc<dyn MigrationStepFactory>) {
        self.0.push(factory);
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

        let native_major = P::Protocol::VERSION.major;
        let native_peer = std::any::TypeId::of::<P>();
        let channel = P::Protocol::CHANNEL_ID;
        let by_older: HashMap<u16, &Rc<dyn MigrationStepFactory>> = self
            .0
            .iter()
            .map(|step| (step.older_version().major, step))
            .collect();

        for step in &self.0 {
            if step.channel() != channel || step.newer_channel() != channel {
                return Err(ListenError::InvalidMigration("channel mismatch"));
            }

            let older = step.older_version().major;
            let newer = step.newer_major();

            if older >= newer || newer > native_major {
                return Err(ListenError::InvalidMigration(
                    "missing or non-adjacent major",
                ));
            }
        }

        // Verify every registered older major has an acyclic chain reaching the native major & peer.
        for start in &self.0 {
            let mut visited = HashSet::new();
            let mut current = start;

            loop {
                let older = current.older_version().major;

                if !visited.insert(older) {
                    return Err(ListenError::InvalidMigration(
                        "missing or non-adjacent major",
                    ));
                }

                let next_major = current.newer_major();

                if next_major == native_major {
                    if current.newer_peer() != native_peer {
                        return Err(ListenError::InvalidMigration("provider mismatch"));
                    }

                    break;
                }

                let Some(&next) = by_older.get(&next_major) else {
                    return Err(ListenError::InvalidMigration(
                        "missing or non-adjacent major",
                    ));
                };

                if current.newer_peer() != next.older_peer() {
                    return Err(ListenError::InvalidMigration("provider mismatch"));
                }

                current = next;
            }
        }

        Ok(())
    }

    pub(crate) fn find_path(&self, major: u16) -> Option<MigrationPath> {
        let mut steps = Vec::new();
        let mut visited = HashSet::new();
        let mut current_major = major;

        loop {
            if !visited.insert(current_major) {
                return None;
            }

            let step = self
                .0
                .iter()
                .find(|s| s.older_version().major == current_major)?;

            steps.push(Rc::clone(step));
            current_major = step.newer_major();
            if !self
                .0
                .iter()
                .any(|s| s.older_version().major == current_major)
            {
                break;
            }
        }

        MigrationPath::new(steps)
    }

    pub(crate) fn collect_majors(&self, native: u16) -> Vec<u16> {
        self.0
            .iter()
            .map(|step| step.older_version().major)
            .chain([native])
            .collect()
    }
}
