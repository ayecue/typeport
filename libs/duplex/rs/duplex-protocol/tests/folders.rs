use std::path::Path;

use duplex_protocol::Definition;
use typedef_schema::VersionedDefinition;

use crate::support::folders::{
    DUPLEX_DEFINITIONS, EXTERNAL_FOLDERS, collect_definition_folders, create_library,
};

#[test]
fn should_load_every_folder_of_versions() {
    let mut definition_folders = Vec::new();

    for folder in DUPLEX_DEFINITIONS {
        collect_definition_folders(
            &Path::new(env!("DUPLEX")).join(folder),
            &mut definition_folders,
        );
    }

    definition_folders
        .extend(EXTERNAL_FOLDERS.map(|folder| Path::new(env!("DUPLEX_TS")).join(folder)));
    definition_folders.sort();

    let failures: Vec<String> = definition_folders
        .iter()
        .filter_map(
            |folder| match create_library(folder).load::<Definition>(folder) {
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
            },
        )
        .collect();

    assert!(
        definition_folders.len() > EXTERNAL_FOLDERS.len(),
        "no folders under libs/duplex/"
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
