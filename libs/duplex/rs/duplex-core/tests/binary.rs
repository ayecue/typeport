use duplex_core::{ChannelOptions, Error, ErrorCode, Role};
use duplex_test_support::Memory;
use duplex_test_support::binary::{
    FixtureFile, decode, encode_bytes, encode_bytes_at_minor, format_hex, parse_hex,
};
use duplex_test_support::fixtures::calculator_client::{Add, Divide, DivisionFailure, Log, User};
use duplex_test_support::fixtures::calculator_provider::{
    self as provider, Calculator, Phase, ProgressRef, Step, StepRef,
};
use duplex_test_support::fixtures::create_credentials;
use duplex_test_support::fixtures::layouts::{
    CharacterLayout, DefaultLayout, EntryLayout, Example, Flags, GREETING, NumberLayout, PRECISION,
    Shape, Signal,
};
use duplex_test_support::fixtures::login_client::Member;
use duplex_test_support::fixtures::login_provider::Service;
use duplex_test_support::frames::{Frame, Slice};
use duplex_test_support::future::poll_ready_output;
use typecast_binary::{Binary, BinaryReader, BinaryWriter};
use typecast_core::{BorrowDecode, Decode, Encode, ValidatedDecode};
use typedef_core::{Validation, ValidationError};

use crate::support::binary::{
    ALIASED_BATCH, BATCH, FAILURE_BATCH, MALFORMED_TEXT_BODY, OPEN_BATCH, create_body_values,
    create_entries, create_example, create_flags, create_keywords, create_layout_values,
    create_print_layout, create_progress, create_raw, create_shapes, create_signals,
    verify_round_trip,
};
use crate::support::security::SECURE_FIXTURES;
use crate::support::{create_log, create_log_recorder};

#[test]
fn should_lay_out_fields_after_their_flags_in_their_order() {
    let value = create_example();
    let bytes = encode_bytes(&value);

    assert_eq!(bytes, [1, 4, b't', b'e', b's', b't', 0xac, 0x02]);
    verify_round_trip(&value);
}

#[test]
fn should_write_integers_as_varints() {
    let numbers = NumberLayout {
        u8: 255,
        u16: 1,
        u32: 128,
        u64: u64::MAX,
        i8: -1,
        i16: -1,
        i32: 1,
        i64: i64::MIN,
        f32: -1.25,
        f64: 0.1,
    };
    let bytes = encode_bytes(&numbers);

    assert_eq!(&bytes[..5], [255, 1, 0x80, 1, 0xff]);
    assert_eq!(bytes.len(), 1 + 1 + 2 + 10 + 1 + 1 + 1 + 10 + 4 + 8);
    verify_round_trip(&numbers);
}

#[test]
fn should_hold_booleans_and_presences_in_flags() {
    let flags = create_flags();
    let bytes = encode_bytes(&flags);

    assert_eq!(bytes, [0b0010_0111, 0b0001_1011, 1, b't']);
    verify_round_trip(&flags);
    verify_round_trip(&Flags {
        maybe: None,
        nullable: Some(false),
        either: Some(Some(true)),
        text: None,
        ..flags
    });
}

#[test]
fn should_reject_flags_no_field_uses() {
    let result = decode::<Example>(&[0b10, 0, 0]);

    assert_eq!(
        result,
        Err(typecast_binary::Error::Decode(
            typecast_binary::DecodeFailure::InvalidFlags
        ))
    );
}

#[test]
fn should_write_characters_as_their_code_points() {
    let characters = CharacterLayout {
        letter: 'é',
        letters: vec![Some('a'), None],
    };
    let bytes = encode_bytes(&characters);

    assert_eq!(bytes, [0xe9, 1, 2, 1, b'a', 0]);
    verify_round_trip(&characters);
}

#[test]
fn should_write_a_flattened_struct_where_its_field_is() {
    let print_layout = create_print_layout();
    let bytes = encode_bytes(&print_layout);

    assert_eq!(bytes, [1, b'a', 1]);
    verify_round_trip(&print_layout);
}

#[test]
fn should_tag_variants_with_their_index() {
    let shapes = create_shapes();
    let bytes = shapes.each_ref().map(|shape| encode_bytes(shape)[0]);

    assert_eq!(bytes, [0, 1, 2]);
    assert_eq!(encode_bytes(&shapes[2]), [2, 1, 2, 3]);
    for shape in &shapes {
        verify_round_trip(shape);
    }
}

#[test]
fn should_reject_an_unknown_variant_or_member() {
    let variant = decode::<Shape>(&[3]);
    let member = decode::<Phase>(&[3]);

    assert_eq!(
        variant,
        Err(typecast_binary::Error::Decode(
            typecast_binary::DecodeFailure::UnknownVariant {
                index: 3,
                name: "Shape",
            }
        ))
    );
    assert_eq!(
        member,
        Err(typecast_binary::Error::Decode(
            typecast_binary::DecodeFailure::UnknownMember {
                value: 3,
                name: "Phase",
            }
        ))
    );
}

#[test]
fn should_name_fields_after_rust_keywords_raw() {
    let keywords = create_keywords();
    let bytes = encode_bytes(&keywords);

    assert_eq!(bytes, [1, 1, 0]);
    verify_round_trip(&keywords);
}

#[test]
fn should_reject_trailing_and_missing_bytes() {
    let trailing_result = decode::<Phase>(&[0, 0]);
    let missing_result = decode::<Example>(&[0, 4, b't']);

    assert_eq!(
        trailing_result,
        Err(typecast_binary::Error::Decode(
            typecast_binary::DecodeFailure::InputRemainder
        ))
    );
    assert_eq!(
        missing_result,
        Err(typecast_binary::Error::Decode(
            typecast_binary::DecodeFailure::InputEnd
        ))
    );
}

#[test]
fn should_round_trip_nested_layouts_with_every_optional_state() {
    for note in [None, Some(None), Some(Some("almost"))] {
        verify_round_trip(&create_progress(note));
    }
}

#[test]
fn should_write_members_as_their_given_values() {
    let bytes = encode_bytes(&create_signals());

    assert_eq!(bytes, [9, 2, 1, 9]);
    assert_eq!(u32::from(Signal::Kill), 9);
    assert_eq!(Signal::try_from(2), Ok(Signal::Interrupt));
    assert_eq!(Signal::try_from(3), Err(3));
    assert_eq!(
        decode::<Signal>(&[3]),
        Err(typecast_binary::Error::Decode(
            typecast_binary::DecodeFailure::UnknownMember {
                value: 3,
                name: "Signal",
            }
        ))
    );
    verify_round_trip(&create_signals());
}

#[test]
fn should_write_fixed_widths_little_endian_and_bytes_after_their_length() {
    let bytes = encode_bytes(&create_raw());

    assert_eq!(
        bytes,
        [
            0xef, 0xbe, 0xad, 0xde, 5, 0, 0, 0, 0, 1, 0, 0, 3, 1, 2, 3, 2, 0, 1, 255
        ]
    );
    verify_round_trip(&create_raw());
}

#[test]
fn should_fill_the_defaults_of_a_struct() {
    let defaults = DefaultLayout::default();

    assert_eq!(
        defaults,
        DefaultLayout {
            precision: PRECISION,
            greeting: GREETING.to_owned(),
            signal: Signal::Kill,
            ratio: 0.5,
            offset: -3,
            note: None,
            initial: 'a',
            loud: true,
            level: 7,
        }
    );
}

#[test]
fn should_read_a_field_a_peer_of_an_older_minor_left_out_as_its_default() {
    let changed_layout = DefaultLayout {
        level: 1,
        precision: 4,
        ..DefaultLayout::default()
    };
    let bytes = encode_bytes_at_minor(&changed_layout, 0);
    let mut reader = BinaryReader::new(&bytes).with_minor(0);
    let decoded_value = DefaultLayout::decode(&mut reader)
        .expect("the defaults are decoded from the older minor bytes");

    assert_eq!(
        decoded_value,
        DefaultLayout {
            level: 7,
            ..changed_layout
        }
    );
}

#[test]
fn should_match_the_shared_layout_fixtures() {
    let values = create_layout_values();

    for (name, value) in values {
        FixtureFile::check(name, &format_hex(&value));
    }
}

#[test]
fn should_refuse_a_text_that_is_not_utf8() {
    let bytes = parse_hex(&FixtureFile::get(MALFORMED_TEXT_BODY));
    let decode_result = decode::<Log<'static>>(&bytes);

    assert!(decode_result.is_err());
}

#[test]
fn should_cover_every_shared_fixture() {
    let mut covered_fixtures: Vec<&str> = create_layout_values()
        .into_iter()
        .chain(create_body_values())
        .map(|(name, _)| name)
        .collect();

    covered_fixtures.extend([
        BATCH,
        ALIASED_BATCH,
        FAILURE_BATCH,
        OPEN_BATCH,
        MALFORMED_TEXT_BODY,
    ]);
    covered_fixtures.extend(SECURE_FIXTURES);
    covered_fixtures.sort_unstable();
    assert_eq!(
        covered_fixtures,
        FixtureFile::load_all()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
    );
}

#[test]
fn should_match_the_shared_body_fixtures() {
    let bodies = create_body_values();

    for (name, body) in bodies {
        FixtureFile::check(name, &format_hex(&body));
    }
}

#[test]
fn should_match_the_shared_batch_fixture() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.send(&create_log("adding"))
        .expect("the log notification is sent");

    let posted_batches = queue.take();

    assert_eq!(posted_batches.len(), 1);
    FixtureFile::check(BATCH, &format_hex(&posted_batches[0]));
}

#[test]
fn should_match_the_shared_aliased_batch_fixture() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.send(&create_log("adding"))
        .expect("the log notification is sent");

    let _announcement = queue.take();

    user.send(&create_log("adding"))
        .expect("the log notification is sent");

    let posted_batches = queue.take();

    assert_eq!(posted_batches.len(), 1);
    FixtureFile::check(ALIASED_BATCH, &format_hex(&posted_batches[0]));
}

#[test]
fn should_read_the_alias_a_batch_announced() {
    let (_user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let log_records = create_log_recorder(&calculator);
    let batches = [BATCH, ALIASED_BATCH].map(|name| parse_hex(&FixtureFile::get(name)));

    for batch in batches {
        queue.post(Role::Provider, batch);
    }

    queue.deliver();
    assert_eq!(*log_records.borrow(), ["adding", "adding"]);
}

#[test]
fn should_match_the_shared_open_batch_fixture() {
    let (_member, _service, queue) =
        Memory::open_pair::<Member, Service>(ChannelOptions::default(), &create_credentials());
    let posted_batches = queue.take();

    FixtureFile::check(OPEN_BATCH, &format_hex(&posted_batches[0]));
}

#[test]
fn should_match_the_shared_failure_batch_fixture() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    calculator.handle(|_: provider::Divide, response, _next| {
        response.fail(provider::DivisionFailure::Refusal);
    });

    let _declined_response = user
        .send(&Divide {
            dividend: 1,
            divisor: 2,
            precision: None,
        })
        .expect("the request is sent");
    let _unhandled_response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.step();
    calculator.close(ErrorCode::ClosedChannel);

    let posted_batches = queue.take_batches();

    assert_eq!(posted_batches.len(), 1);
    FixtureFile::check(FAILURE_BATCH, &format_hex(&posted_batches[0]));
}

#[test]
fn should_read_the_failures_of_the_shared_failure_batch_fixture() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let declined_response = user
        .send(&Divide {
            dividend: 1,
            divisor: 2,
            precision: None,
        })
        .expect("the request is sent");
    let unhandled_response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");
    let _ = queue.take();
    let fixture = parse_hex(&FixtureFile::get(FAILURE_BATCH));

    queue.post(Role::Client, fixture);
    queue.deliver();
    assert_eq!(
        poll_ready_output(declined_response),
        Err(Error::Failure(DivisionFailure::Refusal))
    );
    assert_eq!(
        poll_ready_output(unhandled_response),
        Err(Error::Rejection(ErrorCode::UnhandledMessage))
    );
    assert_eq!(user.close_reason(), Some(ErrorCode::ClosedChannel));
}

#[test]
fn should_take_a_frame_length_of_several_bytes() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let text = "x".repeat(300);

    user.send(&create_log(&text))
        .expect("the log notification is sent");

    let batch = Slice::decode(&queue.take()[0]);

    assert_eq!(
        batch.frames,
        [Frame::Message {
            type_id: 0,
            id: None,
            body: encode_bytes(&create_log(&text)),
        }]
    );
}

#[test]
fn should_receive_the_frames_of_a_batch_in_order() {
    let (user, calculator, queue) = Memory::create_pair::<User, Calculator>();
    let log_records = create_log_recorder(&calculator);

    for text in ["first", "second"] {
        user.send(&create_log(text))
            .expect("the log notification is sent");
    }

    queue.deliver();
    assert_eq!(*log_records.borrow(), ["first", "second"]);
}

#[test]
fn should_borrow_the_strings_of_a_message_body() {
    let text = String::from("borrowed");
    let log = Log {
        text: text.as_str().into(),
    };

    assert!(matches!(log.text, std::borrow::Cow::Borrowed(_)));
    assert_eq!(
        encode_bytes(&log),
        encode_bytes(&self::create_log("borrowed"))
    );
}

#[test]
fn should_write_into_a_reused_writer() {
    let mut writer = BinaryWriter::new();

    Encode::<Binary>::encode(&create_log("first"), &mut writer).expect("the log body is encoded");
    writer.clear();
    Encode::<Binary>::encode(&create_log("second"), &mut writer).expect("the log body is encoded");
    assert_eq!(writer.as_slice(), encode_bytes(&create_log("second")));
}

#[test]
fn should_write_record_keys_as_their_type_does() {
    let bytes = encode_bytes(&create_entries());

    assert_eq!(
        bytes,
        [
            2, 1, 4, b'h', b'a', b'n', b'g', 9, 4, b'k', b'i', b'l', b'l', 1, 2, b'a', b'b', 3
        ]
    );
    verify_round_trip(&create_entries());
}

#[test]
fn should_validate_the_keys_of_a_record() {
    let mut value = create_entries();

    value.counts.insert("abcde".to_owned(), 1);

    let bytes = encode_bytes(&value);
    let decode_result = EntryLayout::decode_with_validation(
        &mut BinaryReader::new(&bytes).with_validation(true),
        &Validation::Any,
    );

    assert_eq!(
        decode_result,
        Err(typecast_binary::Error::Invalid(ValidationError {
            path: vec![1, 1],
            requirement: typedef_core::Requirement::MaxLength,
        }))
    );
}

#[test]
fn should_validate_a_value_read_borrowing_its_bytes_as_its_owned_form() {
    let bytes = encode_bytes(&Step {
        name: "Not Validated".to_owned(),
        result: None,
        duration: None,
    });
    let reader = || BinaryReader::new(&bytes).with_validation(true);
    let reference_result = StepRef::decode_ref(&mut reader()).map(StepRef::into_owned);
    let value_result = Step::decode_with_validation(&mut reader(), &Validation::Any);

    assert!(matches!(
        reference_result,
        Err(typecast_binary::Error::Invalid(_))
    ));
    assert_eq!(reference_result, value_result);
}

#[test]
fn should_read_a_value_borrowing_its_bytes_as_its_owned_form() {
    let bytes = encode_bytes(&create_progress(Some(Some("almost"))));
    let value = ProgressRef::decode_ref(&mut BinaryReader::new(&bytes))
        .expect("the progress is read")
        .into_owned();

    assert_eq!(value, create_progress(Some(Some("almost"))));
}
