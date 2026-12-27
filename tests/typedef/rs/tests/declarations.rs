use std::path::Path;
use std::{env, fs};

use typecast_core::Codec;
use typecast_json::Json;
use typedef_core::{FieldMetadata, Metadata, Tag};

#[rustfmt::skip]
#[path = "../../../../libs/typedef/rs/typedef-core/tests/support/declarations.generated.rs"]
mod declarations;

use declarations::{LineLimits, LineLimitsOverlay, Settings};

#[test]
fn should_find_the_setting_field_by_its_exact_tag() {
    let field = FieldMetadata::find_by_tag(Settings::FIELDS, "setting").unwrap();
    let key = Tag::find(field.tags, "setting").unwrap().text().unwrap();

    assert_eq!((field.name, key), ("name", "tool.name"));
    assert_eq!(
        FieldMetadata::find_by_tag(Settings::FIELDS, "Setting"),
        None
    );

    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        fs::write(Path::new(&folder).join("setting.txt"), key).unwrap();
    }
}

#[test]
fn should_distinguish_omitted_null_and_numeric_overlay_values() {
    let original = LineLimits {
        text_per_line: 80,
        tags_per_line: Some(4),
    };
    let mut values = Vec::new();

    for tags_per_line in [None, Some(None), Some(Some(0)), Some(Some(u32::MAX))] {
        let overlay = LineLimitsOverlay {
            tags_per_line,
            ..LineLimitsOverlay::default()
        };
        let updated = overlay.apply(&original);

        assert_eq!(updated.text_per_line, 80);
        values.push(updated.tags_per_line);
    }

    assert_eq!(values, [Some(4), None, Some(0), Some(u32::MAX)]);
    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        fs::write(
            Path::new(&folder).join("overlay.json"),
            Json::to_bytes(&values).unwrap(),
        )
        .unwrap();
    }
}
