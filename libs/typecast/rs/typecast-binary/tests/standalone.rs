use std::collections::BTreeMap;

use typecast_binary::{BinaryReader, BinaryWriter, EncodeFailure, Error};

use crate::support::nested::codec::{PayloadCodec, PayloadRef};
use crate::support::nested::definition::{Catalog, Entry, Payload, Tag};
use crate::support::nested::sample::NestedSample;

#[test]
fn should_round_trip_containers_of_local_types() {
    for payload in NestedSample::create_payloads() {
        let bytes = NestedSample::encode(&payload, 1).expect("the payload encodes");
        let reader = BinaryReader::new(&bytes)
            .with_minor(1)
            .with_validation(true);

        assert_eq!(
            NestedSample::decode(&mut reader.clone()).as_ref(),
            Ok(&payload)
        );
        assert_eq!(
            NestedSample::decode_ref(&mut reader.clone()).map(PayloadRef::into_owned),
            Ok(payload)
        );
    }
}

#[test]
fn should_write_the_bytes_of_the_integrated_codec_at_each_minor() {
    for payload in NestedSample::create_payloads() {
        for minor in [0, 1] {
            let bytes = NestedSample::encode(&payload, minor).expect("the payload encodes");
            let reader = BinaryReader::new(&bytes)
                .with_minor(minor)
                .with_validation(true);
            let integrated_payload = NestedSample::decode_integrated(&mut reader.clone())
                .expect("the integrated codec decodes the payload");

            assert_eq!(
                NestedSample::encode_integrated(&integrated_payload, minor),
                Ok(bytes.clone())
            );
            NestedSample::assert_decoder_parity(&reader);
        }
    }
}

#[test]
fn should_limit_utf16_le_keys_to_their_record() {
    let payload = Payload::Indexed(BTreeMap::from([(
        "é".into(),
        Entry {
            label: "é".into(),
            tag: Tag::Alpha,
            note: Some("é".into()),
        },
    )]));

    assert_eq!(
        NestedSample::encode(&payload, 1),
        Ok(vec![4, 1, 1, 0xe9, 0, 0, 1, 195, 169, 1, 1, 0xe9, 0])
    );

    let mut containers = NestedSample::create_containers();

    containers.catalogs = BTreeMap::from([(
        "é".into(),
        Catalog {
            names: BTreeMap::from([("é".into(), "é".into())]),
            pages: vec!["é".into()],
        },
    )]);

    let bytes =
        NestedSample::encode(&Payload::Nested(vec![containers]), 1).expect("the containers encode");
    let catalogs = [
        1, 1, 0xe9, 0, 1, 2, 0xc3, 0xa9, 2, 0xc3, 0xa9, 1, 2, 0xc3, 0xa9,
    ];

    assert!(
        bytes
            .windows(catalogs.len())
            .any(|window| window == catalogs)
    );
}

#[test]
fn should_report_the_validation_errors_of_the_integrated_codec() {
    for (payload, path) in NestedSample::create_invalid_payloads() {
        let encoded = NestedSample::encode(&payload, 1);

        if matches!(encoded, Err(Error::Encode(EncodeFailure::OutOfRange))) {
            continue;
        }

        let bytes = encoded.expect("encoding does not validate");
        let reader = BinaryReader::new(&bytes).with_minor(1);

        assert_eq!(
            NestedSample::decode(&mut reader.clone()).as_ref(),
            Ok(&payload)
        );

        let reader = reader.with_validation(true);
        let Err(Error::Invalid(error)) = NestedSample::decode(&mut reader.clone()) else {
            panic!("{payload:?} is invalid");
        };

        assert_eq!(error.path, path, "{payload:?}");
        NestedSample::assert_decoder_parity(&reader);
    }
}

#[test]
fn should_report_the_decode_errors_of_the_integrated_codec() {
    let payload = Payload::Nested(vec![NestedSample::create_containers()]);
    let bytes = NestedSample::encode(&payload, 1).expect("the payload encodes");

    for validates in [false, true] {
        for length in 0..bytes.len() {
            let reader = BinaryReader::new(&bytes[..length])
                .with_minor(1)
                .with_validation(validates);

            assert!(NestedSample::decode(&mut reader.clone()).is_err());
            NestedSample::assert_decoder_parity(&reader);
        }

        for index in 0..bytes.len() {
            let mut invalid_bytes = bytes.clone();

            invalid_bytes[index] = 0xff;

            NestedSample::assert_decoder_parity(
                &BinaryReader::new(&invalid_bytes)
                    .with_minor(1)
                    .with_validation(validates),
            );
        }
    }
}

#[test]
fn should_restore_the_writer_when_a_nested_member_is_unavailable() {
    let entry = Entry {
        tag: Tag::Gamma,
        ..NestedSample::create_entry("a")
    };
    let mut writer = BinaryWriter::new();

    writer.write_byte(7);
    writer.set_minor(0);

    assert_eq!(
        PayloadCodec::encode(&Payload::Listed(vec![None, Some(entry)]), &mut writer),
        Err(Error::Encode(EncodeFailure::Unavailable))
    );
    assert_eq!(writer.as_slice(), [7]);
}
