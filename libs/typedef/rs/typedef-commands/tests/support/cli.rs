use clap::Parser;
use typedef_commands::{HistoryCommand, SchemaRootTable};

#[derive(Debug, Parser)]
#[command(name = "typeport-test")]
pub struct Cli {
    #[command(subcommand)]
    pub command: HistoryCommand,
}

#[derive(Debug, Parser)]
#[command(name = "typeport-root-test")]
pub struct RootCli {
    #[command(flatten)]
    pub roots: SchemaRootTable,
}
