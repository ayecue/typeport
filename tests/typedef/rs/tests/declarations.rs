use std::path::Path;
use std::{env, fs};

use serde::Deserialize;
use typecast_core::Codec;
use typecast_json::Json;
use typedef_core::{FieldMetadata, Metadata, Tag};
use typedef_test_support::fixtures::declarations::{LineLimits, LineLimitsOverlay, Settings};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypedefVector {
    metadata: MetadataVector,
    overlay: OverlayVector,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetadataVector {
    tag: String,
    wrong_case_tag: String,
    expected_field: String,
    expected_value: String,
    expected_default: String,
}

#[derive(Deserialize)]
struct OverlayVector {
    #[serde(rename = "initialTextPerLine")]
    initial_text: u32,
    #[serde(rename = "initialTagsPerLine")]
    initial_tags: u32,
    #[serde(rename = "expectedTagsPerLine")]
    expected_tags: Vec<Option<u32>>,
}

fn load_vector() -> TypedefVector {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vectors/compatibility.json");
    let text = fs::read_to_string(path).unwrap();

    serde_json::from_str(&text).unwrap()
}

#[test]
fn should_find_the_setting_field_by_its_exact_tag() {
    let vector = load_vector().metadata;
    let field = FieldMetadata::find_by_tag(Settings::FIELDS, &vector.tag).unwrap();
    let key = Tag::find(field.tags, &vector.tag).unwrap().text().unwrap();

    assert_eq!(
        (field.name, key),
        (
            vector.expected_field.as_str(),
            vector.expected_value.as_str()
        )
    );
    assert_eq!(
        FieldMetadata::find_by_tag(Settings::FIELDS, &vector.wrong_case_tag),
        None
    );
    assert_eq!(Settings::default().name, vector.expected_default);

    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        let root = Path::new(&folder);

        fs::write(root.join("setting.txt"), key).unwrap();

        if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
            assert_eq!(
                fs::read_to_string(root.join("default.txt")).unwrap(),
                vector.expected_default
            );
            assert_eq!(
                fs::read_to_string(root.join("typescript/setting.txt")).unwrap(),
                vector.expected_value
            );
        }
    }
}

#[test]
fn should_distinguish_omitted_null_and_numeric_overlay_values() {
    let vector = load_vector().overlay;
    let original = LineLimits {
        text_per_line: vector.initial_text,
        tags_per_line: Some(vector.initial_tags),
    };
    let mut values = Vec::new();

    for tags_per_line in [None, Some(None), Some(Some(0)), Some(Some(u32::MAX))] {
        let overlay = LineLimitsOverlay {
            tags_per_line,
            ..LineLimitsOverlay::default()
        };
        let updated = overlay.apply(&original);

        assert_eq!(updated.text_per_line, vector.initial_text);
        values.push(updated.tags_per_line);
    }

    assert_eq!(values, vector.expected_tags);
    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        let root = Path::new(&folder);

        fs::write(root.join("overlay.json"), Json::to_bytes(&values).unwrap()).unwrap();

        if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
            for relative in ["tags.json", "typescript/overlay.json"] {
                let bytes = fs::read(root.join(relative)).unwrap();
                let decoded = Json::from_bytes::<Vec<Option<u32>>>(&bytes).unwrap();

                assert_eq!(decoded, vector.expected_tags);
            }
        }
    }
}
