use duplex_core::CORE;
use typedef_schema::TypeFingerprint;

use crate::support::definition::CoreDefinition;

#[test]
fn should_match_the_latest_core_version() {
    let versions = CoreDefinition::load_versions();
    let latest = versions.latest().expect("the core has a version").version;

    assert_eq!((CORE.major, CORE.minor), (latest.major, latest.minor));
}

#[test]
fn should_preserve_layout_fingerprints_in_every_core() {
    let versions = CoreDefinition::load_versions();
    let mismatches: Vec<String> = versions
        .versions()
        .iter()
        .flat_map(|version| {
            CoreDefinition::LAYOUT_FINGERPRINTS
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
