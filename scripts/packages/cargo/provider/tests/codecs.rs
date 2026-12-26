use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::generation::OutputFolder;
use sample_provider::gauge::Gauge;

#[test]
fn should_use_duplex_test_support_outside_the_repository() {
    let gauge = Gauge::default();
    let bytes = BinaryCodec::encode_bytes(&gauge);

    assert_eq!(BinaryCodec::decode::<Gauge>(&bytes).unwrap(), gauge);

    let codecs = concat!(env!("CARGO_MANIFEST_DIR"), "/codecs");
    let codec = std::fs::read_to_string(format!("{codecs}/minors.src")).unwrap();

    assert!(codec.contains("\nexport MINOR = 1\n"));
    OutputFolder::create_greyscript(codecs, "app").assert_up_to_date("minors.src", codec);
}
