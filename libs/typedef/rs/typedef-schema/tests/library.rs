use crate::support::library::Fixture;

#[test]
fn should_require_commit_after_local_and_dependency_model_changes() {
    let fixture = Fixture::new("library-model-guard");

    Fixture::append_edit(&fixture.local);

    let error = fixture.load_local().expect_err("an edited model");

    assert!(error.contains("local"), "{error}");
    assert!(error.contains("typeport commit"), "{error}");

    fixture.commit(&fixture.local);
    fixture.load_local().expect("the local commit");
    Fixture::append_edit(&fixture.dependency);

    let error = fixture
        .load_local()
        .expect_err("an edited dependency model");

    assert!(error.contains("dependency"), "{error}");
    assert!(error.contains("typeport commit"), "{error}");

    fixture.commit(&fixture.dependency);
    fixture.load_local().expect("the dependency commit");

    let _ = std::fs::remove_dir_all(&fixture.root);
}

#[test]
fn should_accept_crlf_model_checkouts() {
    let fixture = Fixture::new("library-crlf-models");

    for folder in [&fixture.local, &fixture.dependency] {
        let source = std::fs::read_to_string(folder.join("model.schema")).expect("the model");

        Fixture::write_model(folder, &source.replace('\n', "\r\n"));
    }

    fixture.load_local().expect("CRLF normalization");

    let _ = std::fs::remove_dir_all(&fixture.root);
}
