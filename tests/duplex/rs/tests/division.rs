use std::path::Path;
use std::{env, fs};

use duplex_core::{Message, Protocol};
use duplex_test_support::fixtures::{calculator_client as client, calculator_provider as provider};
use typecast_binary::{Binary, DecodeFailure, Error};
use typecast_core::Codec;

#[test]
fn should_encode_the_division_request_and_decode_the_remainder() {
    assert_eq!(client::Calculation::VERSIONS[1].fingerprint, 2_475_695_100);
    assert_eq!(client::Divide::ID, 2);

    let request = client::Divide {
        dividend: 301,
        divisor: 3,
        precision: Some(12),
    };
    let bytes = Binary::to_bytes(&request).unwrap();

    assert_eq!(bytes, [0xda, 4, 6, 1, 12]);
    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        fs::write(Path::new(&folder).join("divide.bin"), bytes).unwrap();
    }

    assert_eq!(
        Binary::from_bytes::<client::Quotient>(&[1, 0xc8, 1, 2]).unwrap(),
        client::Quotient::WithRemainder {
            value: 100,
            remainder: 1
        }
    );
}

#[test]
fn should_reject_undeclared_precision_flags() {
    assert_eq!(
        Binary::from_bytes::<provider::Divide>(&[0xda, 4, 6, 2]),
        Err(Error::Decode(DecodeFailure::InvalidFlags))
    );
}
