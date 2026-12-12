use std::process::ExitCode;

use typeport_cli::TypeportApp;

fn main() -> ExitCode {
    TypeportApp::new(TypeportApp::create_builtin_registry()).run()
}
