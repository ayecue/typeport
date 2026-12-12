use std::process::ExitCode;

use reman_es_duplex::Duplex;
use reman_es_schema::Schema;
use reman_worker::Worker;

fn main() -> ExitCode {
    Worker::new().ecosystem(Schema).ecosystem(Duplex).serve()
}
