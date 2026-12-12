use duplex_protocol::{ImportMinorError, MigrationPlanError};
use typedef_schema::Version;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BindingError {
    #[error("{0} declares no protocol")]
    NoProtocol(Version),
    #[error("{0} has the status unsupported, so no peer can use it")]
    Unavailable(Version),
    #[error(transparent)]
    ImportMinor(#[from] ImportMinorError),
    #[error(
        "the majors import `{schema}` {older} and {newer}; a migration references the types of an imported schema in one module, so both majors must import the same major"
    )]
    ImportMajors {
        schema: String,
        older: Version,
        newer: Version,
    },
    #[error(transparent)]
    Migration(#[from] MigrationPlanError),
}
