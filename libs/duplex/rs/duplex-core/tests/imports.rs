use duplex_test_support::binary::{decode, encode_bytes_at_minor};
use duplex_test_support::fixtures::measure_provider::Normalize;
use duplex_test_support::fixtures::units::{Length, Unit};
use typecast_binary::{Binary, BinaryReader};
use typecast_core::Decode;

#[test]
fn should_write_an_imported_type_at_the_minor_of_its_schema_that_the_protocol_minor_imports() {
    let normalize = Normalize {
        length: Length {
            value: 3,
            unit: Unit::Inch,
            precision: 2,
        },
    };
    let bytes = encode_bytes_at_minor(&normalize, 0);
    let mut reader = BinaryReader::new(&bytes).with_minor(0);
    let decoded_message =
        <Normalize as Decode<Binary>>::decode(&mut reader).expect("the message decodes");

    assert_eq!(decoded_message, normalize);
    assert_eq!(decode::<Normalize>(&bytes), Ok(normalize));
}
