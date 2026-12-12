use duplex_protocol::Status;
use typedef_schema::{MajorData, MajorFooter, Version};

#[test]
fn should_decode_duplex_statuses_and_the_model_hash_from_the_format_4_golden() {
    let file = std::path::Path::new(env!("DUPLEX"))
        .join("../typedef/rs/typedef-schema-history/tests/fixtures/model.data");
    let bytes = std::fs::read(&file).expect("the history golden");
    let data = MajorData::parse(&file, &bytes).expect("format 4");
    let statuses = Status::decode_footer_extension(&data.footer.extension).expect("the statuses");

    assert_eq!(
        statuses,
        [
            (Version::new(1, 0), Status::Current),
            (
                Version::new(1, 1),
                Status::Deprecation("use 2.0".to_owned()),
            ),
            (Version::new(2, 0), Status::Unavailable),
        ]
    );
    assert_eq!(
        data.footer.model_hash,
        MajorFooter::hash_model_source(b"struct Animal {}\r\n")
    );
    assert_eq!(data.files[0].encoding_revision, 0);
    assert_eq!(data.files[1].encoding_revision, 0);
}
