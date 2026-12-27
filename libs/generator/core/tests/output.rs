use std::path::Path;

use typeport_generator_core::{FileState, OutputFile};

#[test]
fn should_write_only_files_whose_text_changed() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("typeport-generator-core/files");
    let _ = std::fs::remove_dir_all(&folder);
    let file = OutputFile::new("a.txt", "a\n").with_folder(&folder);

    assert_eq!(file.compare(), FileState::Missing);
    assert!(file.write().expect("the file is written"));
    assert!(!file.write().expect("the file is current"));

    std::fs::write(&file.path, "a\r\n").expect("the CRLF checkout");

    assert_eq!(file.compare(), FileState::Current);

    std::fs::write(&file.path, "b\n").expect("the edit");

    assert_eq!(file.compare(), FileState::Stale);
}
