use std::process::ExitCode;

use reman_es_typeport::DefinitionEcosystem;
use reman_worker::Worker;

fn main() -> ExitCode {
    Worker::new()
        .ecosystem(DefinitionEcosystem::SCHEMA)
        .ecosystem(DefinitionEcosystem::DUPLEX)
        .serve()
}
