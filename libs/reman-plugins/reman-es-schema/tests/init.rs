use std::path::Path;

use reman_core::init::Initializer;

use crate::support::{Fixture, create_fixture};

#[test]
fn should_write_a_workspace_file_for_a_folder_of_schemas() {
    let fixture = create_fixture();

    fixture
        .write_file("schemas/settings/model.schema", "use typedef 1.0;\n")
        .write_file("schemas/settings/.history/1.notes", "# 1.0 (open)\n")
        .write_file("schemas/deploy/model.schema", "use typedef 1.0;\n")
        .write_file("schemas/deploy/.history/1.notes", "# 1.0 (open)\n");

    let outcome = Initializer::run(
        &fixture.reman(),
        fixture.root(),
        &Fixture::create_init_options(&[], &[]),
    )
    .unwrap();

    assert_eq!(
        outcome
            .edits
            .read(Path::new("schemas/reman.toml"))
            .unwrap()
            .unwrap(),
        "[workspace]\nlanguage = \"schema\"\n"
    );
}
