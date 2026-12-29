use std::path::PathBuf;

use clap::Subcommand;
use typedef_schema::Version;

use crate::{CommandError, Confirmation, ResponseFile};

#[derive(Debug, Subcommand)]
pub enum HistoryCommand {
    /// Print each model's version and whether its history records it.
    Status {
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
    /// Record each model in its history, creating new versions after confirmation.
    Commit {
        /// Create new versions without confirmation.
        #[arg(long = "confirmed")]
        skip_confirmation: bool,
        /// Skip interactive migration questions and record both directions as manual.
        #[arg(long)]
        manual: bool,
        /// A TOML file of responses to a new major's migration questions, such as `[rename] "World.port" = "daemon_port"`.
        #[arg(long)]
        responses: Option<PathBuf>,
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
    /// Lock the open version of each folder.
    Lock {
        /// Also lock the open versions of imported schemas.
        #[arg(long)]
        with_imports: bool,
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
    /// Check the model, locked versions, footer and generated notes against the history.
    Check {
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
    /// Print the records of `.history` data files as text.
    ///
    /// `git diff` prints the `.history/*.data` files this way after
    /// `git config diff.typeport-history.textconv "typeport show"`.
    Show {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Print the entries added and removed between two versions.
    Diff {
        folder: PathBuf,
        from: String,
        to: String,
    },
}

#[derive(Debug, Clone)]
pub enum FolderOperation {
    Status,
    Commit {
        confirmation: Confirmation,
        responses: ResponseFile,
    },
    Lock {
        with_imports: bool,
    },
    Check,
    Show,
    Diff {
        from: Version,
        to: Version,
    },
}

impl HistoryCommand {
    pub fn into_operation(self) -> Result<(FolderOperation, Vec<PathBuf>), CommandError> {
        Ok(match self {
            Self::Status { folders } => (FolderOperation::Status, folders),
            Self::Commit {
                skip_confirmation,
                manual,
                responses,
                folders,
            } => {
                let mut responses = responses
                    .map(|file| ResponseFile::read(&file))
                    .transpose()?
                    .unwrap_or_default();

                if manual {
                    responses.set_manual();
                }

                (
                    FolderOperation::Commit {
                        confirmation: Confirmation::new(skip_confirmation),
                        responses,
                    },
                    folders,
                )
            }
            Self::Lock {
                with_imports,
                folders,
            } => (FolderOperation::Lock { with_imports }, folders),
            Self::Check { folders } => (FolderOperation::Check, folders),
            Self::Show { files } => (FolderOperation::Show, files),
            Self::Diff { folder, from, to } => (
                FolderOperation::Diff {
                    from: Self::parse_version(&from)?,
                    to: Self::parse_version(&to)?,
                },
                vec![folder],
            ),
        })
    }

    fn parse_version(text: &str) -> Result<Version, CommandError> {
        text.parse()
            .map_err(|()| CommandError::new(format!("`{text}` isn't a version such as `1.2`")))
    }
}
