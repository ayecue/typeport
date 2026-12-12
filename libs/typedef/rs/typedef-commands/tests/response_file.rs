use typedef_commands::ResponseFile;
use typedef_schema::ResponseSection;

#[test]
fn should_read_the_responses_of_each_table() {
    let file = std::env::temp_dir().join("typedef-commands-responses.toml");

    std::fs::write(
        &file,
        "[rename]\nWorld = \"Daemon\"\n\"World.port\" = \"daemon_port\"\n\n[up]\n\"Daemon.owner\" = \"copy client\"\n\n[down]\nconversion = \"allow\"\n",
    )
    .unwrap();

    let responses = ResponseFile::read(&file).unwrap().into_responses();

    assert_eq!(
        [
            responses.find(ResponseSection::Rename, "World.port"),
            responses.find(ResponseSection::Up, "Daemon.owner"),
            responses.find(ResponseSection::Down, "conversion"),
        ],
        [Some("daemon_port"), Some("copy client"), Some("allow")]
    );
}

#[test]
fn should_reject_an_unknown_table() {
    let file = std::env::temp_dir().join("typedef-commands-unknown-table.toml");

    std::fs::write(&file, "[sideways]\nA = \"B\"\n").unwrap();

    let error = ResponseFile::read(&file).unwrap_err().to_string();

    assert!(
        error.ends_with("`sideways` is none of the tables `rename`, `up` and `down`"),
        "{error}"
    );
}
