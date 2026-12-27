use std::collections::BTreeMap;

use super::migration;

pub struct DaemonFixture;

impl DaemonFixture {
    pub fn create_daemon() -> migration::Daemon {
        migration::Daemon {
            seed: "test".to_owned(),
            daemon_port: 41741,
            idle_timeout: 600,
            limits: migration::Limits {
                text_per_line: 256,
                tags_per_line: None,
            },
            channels: vec![migration::Channel::Journal, migration::Channel::Remote],
            aliases: BTreeMap::from([("ls".to_owned(), "dir".to_owned())]),
            output: Some(migration::Output::Append {
                path: "/var/log".to_owned(),
                append: true,
            }),
            history: None,
        }
    }
}
