use std::rc::Rc;

use duplex_channel::endpoint::VersionTable;
use duplex_core::{ErrorCode, MessageSegment, Role};
use typecast_core::NEWEST_MINOR;

use crate::migration::{MigrationContext, MigrationStep, MigrationStepFactory};

/// Blueprint for a validated chain of migration steps from an older major to the native major.
#[derive(Clone)]
pub(crate) struct MigrationPath(Rc<[Rc<dyn MigrationStepFactory>]>);

impl MigrationPath {
    pub(crate) fn new(steps: Vec<Rc<dyn MigrationStepFactory>>) -> Option<Self> {
        let first = steps.first()?;
        let mut major = first.older_version().major;
        let mut peer = first.older_peer();
        let channel = first.channel();

        for step in &steps {
            if step.older_version().major != major
                || step.older_peer() != peer
                || step.channel() != channel
                || step.newer_channel() != channel
                || step.newer_major() <= major
            {
                return None;
            }

            major = step.newer_major();
            peer = step.newer_peer();
        }

        Some(Self(steps.into()))
    }

    pub(crate) fn versions(&self) -> VersionTable {
        let first = &self.0[0];

        VersionTable {
            version: first.older_version(),
            versions: first.versions(),
        }
    }

    pub(crate) fn instantiate(&self, context: MigrationContext) -> MigrationSession {
        let steps: Rc<[Rc<dyn MigrationStep>]> = self
            .0
            .iter()
            .map(|factory| factory.instantiate(context))
            .collect();

        MigrationSession(steps)
    }
}

/// Live per-connection migration session instantiated from a [`MigrationPath`].
#[derive(Clone)]
pub(crate) struct MigrationSession(Rc<[Rc<dyn MigrationStep>]>);

impl MigrationSession {
    pub(crate) fn migrate_open(&self, payload: &[u8], minor: u16) -> Result<Vec<u8>, ErrorCode> {
        let (first, remainder) = self
            .0
            .split_first()
            .expect("a migration session has at least one step");
        let mut bytes = first.migrate_open(payload, minor, NEWEST_MINOR)?;

        for link in remainder {
            bytes = link.migrate_open(&bytes, NEWEST_MINOR, NEWEST_MINOR)?;
        }

        Ok(bytes)
    }

    pub(crate) fn migrate_ack(&self, payload: &[u8], minor: u16) -> Result<Vec<u8>, ErrorCode> {
        let last = self.0.len() - 1;
        let mut links = self.0.iter().rev().enumerate();
        let (_, first) = links
            .next()
            .expect("a migration session has at least one step");
        let write_minor = |step: usize| if step == last { minor } else { NEWEST_MINOR };
        let mut bytes = first.migrate_ack(payload, NEWEST_MINOR, write_minor(0))?;

        for (step, link) in links {
            bytes = link.migrate_ack(&bytes, NEWEST_MINOR, write_minor(step))?;
        }

        Ok(bytes)
    }

    pub(crate) fn migrate_refusal(&self, payload: &[u8], minor: u16) -> Result<Vec<u8>, ErrorCode> {
        let last = self.0.len() - 1;
        let mut links = self.0.iter().rev().enumerate();
        let (_, first) = links
            .next()
            .expect("a migration session has at least one step");
        let write_minor = |step: usize| if step == last { minor } else { NEWEST_MINOR };
        let mut bytes = first.migrate_refusal(payload, NEWEST_MINOR, write_minor(0))?;

        for (step, link) in links {
            bytes = link.migrate_refusal(&bytes, NEWEST_MINOR, write_minor(step))?;
        }

        Ok(bytes)
    }

    pub(super) fn intercept_message(
        &self,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> duplex_channel::endpoint::InterceptOutcome {
        let Some(first) = self.0.first() else {
            return duplex_channel::endpoint::InterceptOutcome::Pass;
        };

        first.intercept_message(type_id, body, minor)
    }

    pub(super) fn migrate_up(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<(u32, Vec<u8>), ErrorCode> {
        debug_assert!(Self::should_migrate_up(segment, receiver));

        let (first, remainder) = self
            .0
            .split_first()
            .expect("a migration session has at least one step");
        let mut output = first.migrate(segment, receiver, type_id, body, minor, NEWEST_MINOR)?;

        for link in remainder {
            let (type_id, body) = output;

            output = link.migrate(
                segment,
                receiver,
                type_id,
                &body,
                NEWEST_MINOR,
                NEWEST_MINOR,
            )?;
        }

        Ok(output)
    }

    pub(super) fn migrate_down(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<(u32, Vec<u8>), ErrorCode> {
        debug_assert!(!Self::should_migrate_up(segment, receiver));

        let last = self.0.len() - 1;
        let mut links = self.0.iter().rev().enumerate();
        let (_, first) = links
            .next()
            .expect("a migration session has at least one step");
        let write_minor = |step: usize| if step == last { minor } else { NEWEST_MINOR };
        let mut output = first.migrate(
            segment,
            receiver,
            type_id,
            body,
            NEWEST_MINOR,
            write_minor(0),
        )?;

        for (step, link) in links {
            let (type_id, body) = output;

            output = link.migrate(
                segment,
                receiver,
                type_id,
                &body,
                NEWEST_MINOR,
                write_minor(step),
            )?;
        }

        Ok(output)
    }

    fn should_migrate_up(segment: MessageSegment, receiver: Role) -> bool {
        (receiver == Role::Provider) != segment.is_response()
    }

    pub(super) fn find_oldest(&self, receiver: Role, type_id: u32) -> Result<u32, ErrorCode> {
        self.0.iter().rev().try_fold(type_id, |type_id, link| {
            link.find_older_message(receiver, type_id)
                .ok_or(ErrorCode::UnsupportedVersion)
        })
    }
}
