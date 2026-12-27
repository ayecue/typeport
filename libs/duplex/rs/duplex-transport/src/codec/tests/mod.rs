#[path = "support/mod.rs"]
mod support;

use std::str::FromStr;

use support::WireFixture;
use typecast_binary::{BinaryWriter, DecodeFailure, Error};
use typedef_core::{FieldAccess, Metadata, RecordKey, Validatable, Validation};

use crate::codec::{
    AckCodec, BatchHeaderCodec, CloseCodec, ErrorCodeCodec, FrameKindCodec, OpenCodec, RefuseCodec,
    RequirementCodec, RoleCodec, RouteCodec, ViolationCodec,
};
use crate::definition::{BatchHeader, ErrorCode, FrameKind, Requirement, Role, Route, Violation};

#[test]
fn should_encode_and_decode_headers_and_routes_matching_captured_fixtures() {
    let header = WireFixture::create_open_batch_header();
    let header_bytes = WireFixture::encode_batch_header(header);
    let route = WireFixture::create_open_batch_route();
    let route_bytes = WireFixture::encode_route(&route);

    assert_eq!(header_bytes, [0x01, 0x01]);
    assert_eq!(
        route_bytes,
        [0x00, 0x32, 0x2f, 0x7f, 0xc9, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        WireFixture::decode_with(&header_bytes, BatchHeaderCodec::decode),
        Ok(header)
    );
    assert_eq!(
        WireFixture::decode_validated_with(&header_bytes, BatchHeaderCodec::decode_with_validation),
        Ok(header)
    );
    assert_eq!(
        WireFixture::decode_with(&header_bytes, BatchHeaderCodec::decode_ref),
        Ok(header)
    );
    assert_eq!(
        WireFixture::decode_validated_with(
            &header_bytes,
            BatchHeaderCodec::decode_ref_with_validation
        ),
        Ok(header)
    );
    assert_eq!(
        WireFixture::decode_with(&route_bytes, RouteCodec::decode),
        Ok(route)
    );
    assert_eq!(
        WireFixture::decode_with(&route_bytes, RouteCodec::decode_ref),
        Ok(route)
    );
}

#[test]
fn should_encode_and_decode_controls_matching_captured_fixtures() {
    let open = WireFixture::create_open_control();
    let open_bytes = WireFixture::encode_open(&open);

    assert_eq!(
        open_bytes,
        [
            0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x49, 0x86, 0xff, 0x31
        ]
    );
    assert_eq!(
        WireFixture::decode_with(&open_bytes, OpenCodec::decode),
        Ok(open)
    );
    assert_eq!(
        WireFixture::decode_validated_with(&open_bytes, OpenCodec::decode_with_validation),
        Ok(open)
    );

    let ack = WireFixture::create_ack(Some("deprecated"));
    let ack_bytes = WireFixture::encode_ack(&ack);

    assert_eq!(ack_bytes[0], 0x01);
    assert_eq!(
        WireFixture::decode_with(&ack_bytes, AckCodec::decode),
        Ok(ack)
    );

    let plain_ack = WireFixture::create_ack(None);
    let plain_ack_bytes = WireFixture::encode_ack(&plain_ack);

    assert_eq!(plain_ack_bytes[0], 0x00);
    assert_eq!(
        WireFixture::decode_with(&plain_ack_bytes, AckCodec::decode),
        Ok(plain_ack)
    );

    let refuse = WireFixture::create_refuse(999);
    let refuse_bytes = WireFixture::encode_refuse(&refuse);

    assert_eq!(
        WireFixture::decode_with(&refuse_bytes, RefuseCodec::decode),
        Ok(refuse)
    );

    let close = WireFixture::create_close();
    let close_bytes = WireFixture::encode_close(close);

    assert_eq!(
        close_bytes,
        [u8::try_from(u32::from(ErrorCode::ClosedChannel)).unwrap()]
    );
    assert_eq!(
        WireFixture::decode_with(&close_bytes, CloseCodec::decode),
        Ok(close)
    );
}

#[test]
fn should_reject_unknown_enum_codes_for_wire_enums() {
    assert_eq!(
        WireFixture::decode_with(&[2], RoleCodec::decode),
        Err(Error::Decode(DecodeFailure::UnknownMember {
            value: 2,
            name: "Role",
        }))
    );
    assert_eq!(
        WireFixture::decode_with(&[99], FrameKindCodec::decode),
        Err(Error::Decode(DecodeFailure::UnknownMember {
            value: 99,
            name: "FrameKind",
        }))
    );
    assert_eq!(
        WireFixture::decode_with(&[0], ErrorCodeCodec::decode),
        Err(Error::Decode(DecodeFailure::UnknownMember {
            value: 0,
            name: "ErrorCode",
        }))
    );
    assert_eq!(
        WireFixture::decode_with(&[99], RequirementCodec::decode),
        Err(Error::Decode(DecodeFailure::UnknownMember {
            value: 99,
            name: "Requirement",
        }))
    );
}

#[test]
fn should_encode_and_decode_bounded_violations() {
    let violation = WireFixture::create_violation(vec![0, 2, 1], Requirement::MaxLength);
    let bytes = WireFixture::encode_violation(&violation);

    assert_eq!(bytes, [3, 0, 2, 1, 2]);
    assert_eq!(
        WireFixture::decode_with(&bytes, ViolationCodec::decode),
        Ok(violation.clone())
    );
    assert_eq!(
        WireFixture::decode_validated_with(&bytes, ViolationCodec::decode_with_validation),
        Ok(violation.clone())
    );
    assert_eq!(
        WireFixture::decode_with(&bytes, ViolationCodec::decode_ref),
        Ok(violation.clone())
    );

    let exact = BinaryWriter::encode_bounded(bytes.len(), |writer| {
        ViolationCodec::encode(&violation, writer)
    });

    assert_eq!(exact, Ok(Some(bytes.clone())));

    let truncated = BinaryWriter::encode_bounded(bytes.len() - 1, |writer| {
        ViolationCodec::encode(&violation, writer)
    });

    assert_eq!(truncated, Ok(None));

    let mut writer = BinaryWriter::from_vec(vec![0xaa]);
    let overflow = writer.write_with_limit(bytes.len() - 1, |writer| {
        ViolationCodec::encode(&violation, writer)
    });

    assert_eq!(overflow, Err(1 + bytes.len()));
    assert_eq!(writer.as_slice(), [0xaa]);
}

#[test]
fn should_borrow_ack_deprecation_from_input_and_convert_to_owned() {
    let ack = WireFixture::create_ack(Some("upgrade soon"));
    let bytes = WireFixture::encode_ack(&ack);
    let range = bytes.as_ptr_range();

    let borrowed = WireFixture::decode_ack_ref(&bytes).expect("borrowed ack decodes");
    let note = borrowed.deprecation.expect("deprecation is present");

    assert!(range.contains(&note.as_ptr()));
    assert_eq!(note, "upgrade soon");
    assert_eq!(borrowed.into_owned(), ack);

    let validated =
        WireFixture::decode_ack_ref_validated(&bytes).expect("validated borrowed ack decodes");

    assert_eq!(validated.deprecation, Some("upgrade soon"));
    assert_eq!(validated.into_owned(), ack);

    let plain = WireFixture::create_ack(None);
    let plain_bytes = WireFixture::encode_ack(&plain);
    let plain_borrowed =
        WireFixture::decode_ack_ref(&plain_bytes).expect("plain borrowed ack decodes");

    assert_eq!(plain_borrowed.deprecation, None);
    assert_eq!(plain_borrowed.into_owned(), plain);
}

#[test]
fn should_preserve_pure_definition_metadata_and_conversions() {
    assert_eq!(u32::from(Role::Provider), 1);
    assert_eq!(Role::try_from(0), Ok(Role::Client));
    assert_eq!(Role::from_str("Provider"), Ok(Role::Provider));
    assert_eq!(Role::Client.as_key(), "Client");

    assert_eq!(u32::from(FrameKind::Fragment), 17);
    assert_eq!(FrameKind::Fragment.byte(), 17);
    assert_eq!(ErrorCode::try_from(16), Ok(ErrorCode::Invalid));
    assert_eq!(Requirement::try_from(6), Ok(Requirement::Limit));

    assert_eq!(BatchHeader::FIELDS.len(), 2);
    assert_eq!(Route::FIELDS.len(), 3);
    assert_eq!(Violation::FIELDS.len(), 2);

    let header = WireFixture::create_open_batch_header();

    assert!(header.find_field("core").is_some());
    assert!(header.find_field("slices").is_some());
    assert!(header.validate(&Validation::Any).is_ok());
}
