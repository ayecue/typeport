use typecast_binary::Binary;
use typecast_core::Codec;
use typecast_json::Json;

use crate::support::codecs::DaemonFixture;
use crate::support::{migration, migration_json};

#[test]
fn should_read_back_what_each_codec_writes() {
    let daemon = DaemonFixture::create_daemon();

    let round_trip_daemons = [
        Binary::from_bytes::<migration::Daemon>(&Binary::to_bytes(&daemon).expect("encodes"))
            .expect("decodes"),
        Json::from_bytes::<migration::Daemon>(&Json::to_bytes(&daemon).expect("encodes"))
            .expect("decodes"),
    ];

    assert_eq!(round_trip_daemons, [daemon.clone(), daemon]);
}

#[test]
fn should_write_the_same_json_with_and_without_the_binary_codec() {
    let json = Json::to_bytes(&DaemonFixture::create_daemon()).expect("encodes");

    let json_daemon: migration_json::Daemon = Json::from_bytes(&json).expect("decodes");

    assert_eq!(Json::to_bytes(&json_daemon).expect("encodes"), json);
}
