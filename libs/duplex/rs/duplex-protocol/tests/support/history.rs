use std::path::PathBuf;

use duplex_protocol::Definition;
use typedef_schema::{DefinitionHistory, SchemaLibrary};

pub const PING_1_0: &str = "use core 1.0;\nprotocol P = \"p\" {\n    client C {}\n    provider D {\n        message Ping {} -> u32 timeout 5s\n    }\n}\n";
pub const PING_TIMEOUT: &str = "use core 1.0;\nprotocol P = \"p\" {\n    client C {}\n    provider D {\n        message Ping {} -> u32 timeout 9s\n    }\n}\n";
pub const PING_DEPRECATION: &str = "use core 1.0;\ndeprecated 1.0 \"use 1.1\";\nprotocol P = \"p\" {\n    client C {}\n    provider D {\n        message Ping {} -> u32 timeout 9s\n    }\n}\n";
pub const PING_CHANNEL: &str = "use core 1.0;\nprotocol P = \"q\" {\n    client C {}\n    provider D {\n        message Ping {} -> u32 timeout 9s\n    }\n}\n";

pub struct ProtocolFolder {
    pub path: PathBuf,
}

impl ProtocolFolder {
    pub fn new(name: &str, model: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("history")
            .join(name);

        let _ = std::fs::remove_dir_all(&path);

        std::fs::create_dir_all(&path).expect("the protocol folder to be created");

        let folder = Self { path };

        folder.write_model(model);

        folder
    }

    pub fn write_model(&self, model: &str) {
        std::fs::write(self.path.join("model.protocol"), model).expect("the model to be written");
    }

    pub fn load(&self) -> DefinitionHistory<Definition> {
        DefinitionHistory::load(&self.path, &mut SchemaLibrary::default())
            .expect("the history to load")
    }
}

impl Drop for ProtocolFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
