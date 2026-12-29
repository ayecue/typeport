mod builder;
mod codec;
mod conversion;
mod failure;
mod path;
mod step;

pub use builder::{BuiltMigration, MigrationBuilder};
pub(crate) use codec::{CodecMigration, PerConnectionStepFactory};
pub use conversion::{Migration, MigrationContext};
pub use failure::MigrationFailure;
pub(crate) use path::{MigrationPath, MigrationSession, MigrationTable};
pub(crate) use step::{MigrationStep, MigrationStepFactory, SharedStepFactory};

#[cfg(test)]
#[path = "tests/support/shared.rs"]
pub(crate) mod test_support;
