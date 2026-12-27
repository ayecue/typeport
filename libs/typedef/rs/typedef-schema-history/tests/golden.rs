use typedef_schema_history::MajorFooter;

use crate::support::golden::{
    FixtureFile, LITERAL_BYTES, MAJOR_BYTES, MODEL_BYTES, literal_data, major_data, model_data,
};

#[test]
fn should_write_the_model_and_patch_golden_bytes() {
    FixtureFile::write_golden("model.data", &model_data(), MODEL_BYTES);
}

#[test]
fn should_read_the_model_and_patch_golden_bytes() {
    assert_eq!(
        FixtureFile::read_golden("model.data", MODEL_BYTES),
        model_data()
    );
}

#[test]
fn should_write_the_major_migration_golden_bytes() {
    FixtureFile::write_golden("major.data", &major_data(), MAJOR_BYTES);
}

#[test]
fn should_read_the_major_migration_golden_bytes() {
    assert_eq!(
        FixtureFile::read_golden("major.data", MAJOR_BYTES),
        major_data()
    );
}

#[test]
fn should_write_every_literal_data_kind_as_golden_bytes() {
    FixtureFile::write_golden("literals.data", &literal_data(), LITERAL_BYTES);
}

#[test]
fn should_read_every_literal_data_kind_as_golden_bytes() {
    assert_eq!(
        FixtureFile::read_golden("literals.data", LITERAL_BYTES),
        literal_data()
    );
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
