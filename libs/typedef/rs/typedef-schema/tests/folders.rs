use std::path::Path;

use typedef_schema::{CommitAction, DefinitionHistory, Schema, SchemaLibrary, VersionedDefinition};

use crate::support::folders::find_schema_folders;

#[test]
fn should_record_the_model_of_every_schema_folder() {
    let mut folders = Vec::new();

    find_schema_folders(
        &Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures"),
        &mut folders,
    );
    folders.sort();

    let failures: Vec<String> = folders
        .iter()
        .filter_map(|folder| {
            let parent = folder.parent().expect("a folder below a root").to_owned();
            let mut library = SchemaLibrary::new([parent]);
            let history = match DefinitionHistory::<Schema>::load(folder, &mut library) {
                Ok(history) => history,
                Err(error) => return Some(error.to_string()),
            };

            if history.plan_commit() != CommitAction::NoChange {
                return Some(format!(
                    "{}: the history doesn't record the model",
                    folder.display()
                ));
            }

            match history.resolve_versions(&mut library) {
                Err(error) => Some(error.to_string()),
                Ok(versions) => {
                    for major in 1..=versions.latest().expect("a version").version.major {
                        let major = versions.find_major(major).expect("the major");

                        for pair in major.versions().windows(2) {
                            let [older, newer] = pair else { unreachable!() };
                            let additions = Schema::compare(
                                &older.definition,
                                &older.additions,
                                &newer.definition,
                                newer.version.minor,
                            )
                            .expect("the comparison oracle");

                            assert_eq!(
                                newer.additions,
                                additions,
                                "{} {}",
                                folder.display(),
                                newer.version
                            );
                        }
                    }

                    None
                }
            }
        })
        .collect();

    assert!(
        folders.iter().any(|folder| folder.ends_with("catalog")),
        "no folder tests/typedef/fixtures/catalog"
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
