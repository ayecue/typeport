use duplex_protocol::Definition;
use typedef_schema::VersionedDefinition;

use crate::support::folders::{DefinitionFolders, EXTERNAL_FOLDERS};

#[test]
fn should_load_every_folder_of_versions() {
    let definition_folders = DefinitionFolders::collect();

    let failures: Vec<String> = definition_folders
        .iter()
        .filter_map(|folder| {
            match DefinitionFolders::create_library(folder).load::<Definition>(folder) {
                Err(error) => Some(error.to_string()),
                Ok(versions) => {
                    for major in 1..=versions.latest().expect("a version").version.major {
                        let major = versions.find_major(major).expect("the major");

                        for pair in major.versions().windows(2) {
                            let [older, newer] = pair else { unreachable!() };
                            let additions = Definition::compare(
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
        definition_folders.len() > EXTERNAL_FOLDERS.len(),
        "no folders under tests/duplex/fixtures/"
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
