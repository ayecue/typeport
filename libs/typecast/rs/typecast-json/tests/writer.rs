use typecast_core::{Codec, Encode};
use typecast_json::{EncodeFailure, Error, Json, JsonWriter};

use crate::support::values::encode;

#[test]
fn should_refuse_numbers_json_cannot_represent() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            Json::to_bytes(&value),
            Err(Error::Encode(EncodeFailure::NonFinite))
        );
    }
}

#[test]
fn should_write_floats_as_their_shortest_text() {
    assert_eq!(encode(&0.1_f32), "0.1");
    assert_eq!(encode(&-2.5_f64), "-2.5");
    assert_eq!(encode(&3.0_f64), "3");
}

#[test]
fn should_separate_the_values_of_a_reused_writer() {
    let mut writer = JsonWriter::new();

    Encode::<Json>::encode(&vec![1_u8, 2], &mut writer).unwrap();
    writer.clear();
    Encode::<Json>::encode(&vec![vec![3_u8], vec![]], &mut writer).unwrap();

    assert_eq!(writer.as_slice(), b"[[3],[]]");
}
