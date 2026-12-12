use std::path::Path;

use duplex_core::CORE;
use typedef_schema::{Schema, TypeFingerprint, VersionHistory};

const LAYOUT_FINGERPRINTS: [(&str, u32); 4] = [
    ("BatchHeader", 1_591_356_387),
    ("Route", 3_445_261_949),
    ("Open", 2_723_582_384),
    ("Refuse", 3_895_813_661),
];

fn load_versions() -> VersionHistory<Schema> {
    VersionHistory::load(&Path::new(env!("DUPLEX")).join("core"))
        .expect("the core definition loads")
}

#[test]
fn should_match_the_latest_core_version() {
    let versions = load_versions();
    let latest = versions.latest().expect("the core has a version").version;

    assert_eq!((CORE.major, CORE.minor), (latest.major, latest.minor));
}

#[test]
fn should_preserve_layout_fingerprints_in_every_core() {
    let versions = load_versions();
    let mismatches: Vec<String> = versions
        .versions()
        .iter()
        .flat_map(|version| {
            LAYOUT_FINGERPRINTS
                .iter()
                .filter_map(move |&(name, reference)| {
                    let fingerprint =
                        version
                            .definition
                            .find_declaration(name)
                            .map(|declaration| {
                                TypeFingerprint::hash_type(
                                    &version.definition,
                                    &version.additions,
                                    &declaration.name,
                                )
                            });

                    (fingerprint != Some(reference))
                        .then(|| format!("{} `{name}`: {fingerprint:?}", version.version))
                })
        })
        .collect();

    assert!(
        mismatches.is_empty(),
        "layout fingerprint mismatches: {mismatches:?}"
    );
}
