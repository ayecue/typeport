use std::path::PathBuf;

use typedef_commands::HistoryRunner;
use typedef_schema::{DefinitionHistory, MigrationResponseTable, Schema, SchemaLibrary};

#[test]
fn should_reject_a_stale_footer_until_commit_refreshes_it() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stale-footer");
    let model = folder.join("model.schema");

    let _ = std::fs::remove_dir_all(&folder);

    std::fs::create_dir_all(&folder).expect("the folder");
    std::fs::write(&model, "tag hint: string on struct;\nstruct A {}\n").expect("the model");

    let mut history = DefinitionHistory::<Schema>::load(&folder, &mut SchemaLibrary::default())
        .expect("the history");

    history
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to commit");
    history.lock().expect("1.0 to lock");
    std::fs::write(
        &model,
        "tag hint: string on struct;\n@hint(\"documented\") struct A {}\n",
    )
    .expect("the ordinary tag change");

    let mut library = SchemaLibrary::default();
    let mut runner = HistoryRunner::<Schema>::new(&mut library);
    let error = runner.check(&folder).expect_err("a stale footer");

    assert!(error.to_string().contains("the footer is stale"));
    assert!(
        error
            .to_string()
            .contains(&format!("typeport commit {}", folder.display()))
    );

    let mut history = DefinitionHistory::<Schema>::load(&folder, &mut SchemaLibrary::default())
        .expect("the history");

    history
        .commit(&MigrationResponseTable::default())
        .expect("the footer to refresh");
    runner.check(&folder).expect("the refreshed footer");

    let source = std::fs::read_to_string(&model).expect("the committed model");

    std::fs::write(&model, source + "// edited\n").expect("the model-only edit");

    let error = runner.check(&folder).expect_err("the model hash");

    assert!(error.to_string().contains("the footer is stale"));

    let mut history = DefinitionHistory::<Schema>::load(&folder, &mut SchemaLibrary::default())
        .expect("the history");

    history
        .commit(&MigrationResponseTable::default())
        .expect("the model hash commit");
    runner.check(&folder).expect("the model hash commit");

    let source = std::fs::read_to_string(&model)
        .expect("the model")
        .replace('\n', "\r\n");

    std::fs::write(&model, source).expect("the CRLF model");
    runner.check(&folder).expect("CRLF normalization");

    let _ = std::fs::remove_dir_all(&folder);
}
