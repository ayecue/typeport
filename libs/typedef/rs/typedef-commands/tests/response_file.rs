use typedef_commands::ResponseFile;
use typedef_schema::ResponseSection;
use typedef_test_support::TempRoot;

#[test]
fn should_read_the_responses_of_each_table() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let file = root.write(
        "responses.toml",
        "[rename]\nWorld = \"Daemon\"\n\"World.port\" = \"daemon_port\"\n\n[up]\n\"Daemon.owner\" = \"copy client\"\n\n[down]\nconversion = \"allow\"\n",
    );

    let responses = ResponseFile::read(&file).unwrap().into_responses();

    assert_eq!(
        [
            responses.find(ResponseSection::Rename, "World"),
            responses.find(ResponseSection::Rename, "World.port"),
            responses.find(ResponseSection::Up, "Daemon.owner"),
            responses.find(ResponseSection::Down, "conversion"),
        ],
        [
            Some("Daemon"),
            Some("daemon_port"),
            Some("copy client"),
            Some("allow")
        ]
    );
}

#[test]
fn should_reject_an_unknown_table() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let file = root.write("unknown-table.toml", "[sideways]\nA = \"B\"\n");

    let error = ResponseFile::read(&file).unwrap_err();

    assert_eq!(
        error.to_string(),
        format!(
            "{}: `sideways` is none of the tables `rename`, `up` and `down`",
            file.display()
        )
    );
}
