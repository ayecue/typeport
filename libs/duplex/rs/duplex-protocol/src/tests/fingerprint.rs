use typedef_schema::TypeFingerprint;

use super::Fingerprint;
use crate::{Definition, ProtocolAdditionTable};

#[test]
fn should_compute_stable_fingerprints_sensitively_to_protocol_wire_shape() {
    let source = r#"use core 1.0;
protocol Echo = "echo" {
    provider Server { message Ask { value: u32 } -> u32 }
    client Client { message Notice {} }
}"#;
    let additions = ProtocolAdditionTable::default();
    let definition = Definition::parse(source).unwrap();
    let hash = Fingerprint::hash_definition(&definition, &additions);
    let renamed = Definition::parse(&source.replace("Ask", "Query")).unwrap();

    assert_eq!(hash, Fingerprint::hash_definition(&renamed, &additions));
    for change in [
        source.replace("\"echo\"", "\"other\""),
        source.replace("value: u32", "value: u64"),
        source.replace("-> u32", "-> u64"),
    ] {
        let changed = Definition::parse(&change).unwrap();

        assert_ne!(hash, Fingerprint::hash_definition(&changed, &additions));
    }

    let schema = Definition::parse("use core 1.0;\nstruct Standalone { value: u32 }").unwrap();

    assert_eq!(
        Fingerprint::hash_definition(&schema, &additions),
        TypeFingerprint::hash_schema(schema.schema(), additions.types())
    );
}
