use typedef_schema_history::{MajorData, MajorFooter};

use crate::support::golden::{
    LITERAL_BYTES, MAJOR_BYTES, MODEL_BYTES, literal_data, major_data, model_data,
};

#[test]
fn should_write_the_model_and_patch_golden_bytes() {
    write_golden("model.data", &model_data(), MODEL_BYTES);
}

#[test]
fn should_read_the_model_and_patch_golden_bytes() {
    assert_eq!(read_golden("model.data", MODEL_BYTES), model_data());
}

#[test]
fn should_write_the_major_migration_golden_bytes() {
    write_golden("major.data", &major_data(), MAJOR_BYTES);
}

#[test]
fn should_read_the_major_migration_golden_bytes() {
    assert_eq!(read_golden("major.data", MAJOR_BYTES), major_data());
}

#[test]
fn should_write_every_literal_data_kind_as_golden_bytes() {
    write_golden("literals.data", &literal_data(), LITERAL_BYTES);
}

#[test]
fn should_read_every_literal_data_kind_as_golden_bytes() {
    assert_eq!(read_golden("literals.data", LITERAL_BYTES), literal_data());
}

#[test]
fn should_keep_the_model_hash_outside_the_record_lock() {
    let data = model_data();
    let lock = data.files[0].lock;
    let mut changed = data.clone();

    changed.footer = MajorFooter {
        model_hash: changed.footer.model_hash.wrapping_add(1),
        ..changed.footer
    };

    assert_eq!(changed.files[0].lock, lock);
    assert_ne!(changed.to_bytes(), data.to_bytes());
}

fn write_golden(name: &str, data: &MajorData, golden: &[u8]) {
    let bytes = data.to_bytes();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);

    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, &bytes).expect("the golden update");
    } else {
        assert_eq!(
            bytes, golden,
            "history format changed; add format 5 with a converter: {name}"
        );
    }
}

fn read_golden(name: &str, bytes: &[u8]) -> MajorData {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);

    MajorData::parse(&file, bytes).expect("the format 4 golden")
}
