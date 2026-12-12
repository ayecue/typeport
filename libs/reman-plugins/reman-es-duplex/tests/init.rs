use reman_core::init::Initializer;

use crate::support::{Fixture, create_fixture};

#[test]
fn should_skip_the_packages_of_a_development_workspace() {
    let fixture = create_fixture();

    fixture
        .write_file("fixtures/echo/model.protocol", "use core 1.0;\n")
        .write_file("fixtures/echo/.history/1.notes", "# 1.0\n\nno changes\n")
        .write_file("fixtures/ping/model.protocol", "use core 1.0;\n")
        .write_file("fixtures/ping/.history/1.notes", "# 1.0\n\nno changes\n")
        .write_file(
            "fixtures/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\ndevelopment = true\n",
        )
        .commit();

    let outcome = Initializer::run(
        &fixture.reman(),
        fixture.root(),
        &Fixture::create_init_options(&[], &[]),
    )
    .unwrap();

    assert_eq!(
        outcome
            .edits
            .paths()
            .filter(|path| path.starts_with("fixtures"))
            .count(),
        0
    );
}
