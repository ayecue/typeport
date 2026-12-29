use sample_provider::gauge::Gauge;
use typecast_binary::Binary;
use typecast_core::Codec;

#[test]
fn should_round_trip_generated_binary_and_greyscript_codecs() {
    let gauge = Gauge::default();
    let bytes = Binary::to_bytes(&gauge).unwrap();

    assert_eq!(Binary::from_bytes::<Gauge>(&bytes).unwrap(), gauge);

    let codecs = concat!(env!("CARGO_MANIFEST_DIR"), "/codecs");
    let codec = std::fs::read_to_string(format!("{codecs}/minors.src")).unwrap();

    assert!(codec.contains("\nexport MINOR = 1\n"));
}
