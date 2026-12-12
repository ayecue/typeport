use std::process::ExitCode;

use typeport_cli::TypeportApp;
use typeport_example_custom_language::SummaryGenerator;
use typeport_generator_core::GeneratorRegistry;

fn main() -> ExitCode {
    TypeportApp::new(GeneratorRegistry::default().with_language(SummaryGenerator)).run()
}
