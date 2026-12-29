use std::cell::Cell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, MessageSegment, Version};
use duplex_provider::{
    InterceptOutcome, Migration, MigrationBuilder, MigrationContext, MigrationFailure, Provider,
};
use duplex_test_support::Memory;
use duplex_test_support::fixtures::inquiry::{
    inquiry_v1_provider as inq_v1, inquiry_v3_provider as inq_v3,
};
use duplex_test_support::fixtures::{
    calculator_provider as calc_v1, calculator_v2_provider as calc_v2,
};
use typecast_binary::{Binary, EncodeFailure, Error};
use typecast_core::{Decode, Encode};

#[test]
fn should_distinguish_unavailable_values_from_malformed_output() {
    assert_eq!(
        MigrationFailure::from_codec(Error::Encode(EncodeFailure::Unavailable)),
        ErrorCode::UnsupportedVersion
    );
    assert_eq!(
        MigrationFailure::from_codec(Error::Encode(EncodeFailure::LengthOverflow)),
        ErrorCode::MalformedMessage
    );
}

#[test]
fn should_allow_direct_multi_major_jump_with_migration_builder() {
    let (near, _far, _queue) = Memory::create_transports();
    let mut provider =
        Provider::<inq_v3::Provider, Memory>::new(&near, ChannelOptions::without_health_checks());

    MigrationBuilder::<inq_v1::Provider, inq_v3::Provider, (), Binary>::stateless()
        .provider_message::<inq_v1::Ask, inq_v3::Ask, _>(|(), msg| {
            Ok(inq_v3::Ask {
                value: msg.value + 10,
            })
        })
        .provider_segment::<inq_v1::Ask, inq_v3::Ask, u32, u32, _>(
            MessageSegment::ResponseEnd,
            |(), value| Ok(value * 2),
        )
        .attach(&mut provider);

    let _channel = provider
        .listen()
        .expect("direct v1 -> v3 jump validates and listens");
}

#[test]
fn should_isolate_per_connection_state_and_intercept_legacy_messages_in_migration_builder() {
    let connection_counter = Rc::new(Cell::new(0_u32));
    let counter_clone = Rc::clone(&connection_counter);

    let factory = MigrationBuilder::<calc_v1::Calculator, calc_v2::Calculator, u32, Binary>::new(
        move |_ctx| {
            let next = counter_clone.get() + 1;

            counter_clone.set(next);

            next * 100
        },
    )
    .provider_message::<calc_v1::Add, calc_v2::Add<'static>, _>(|state, msg| {
        *state += 1;

        Ok(calc_v2::Add {
            terms: std::borrow::Cow::Owned(vec![msg.a, msg.b, i64::from(*state)]),
        })
    })
    .intercept::<calc_v1::Reset, _>(|state, _msg, minor| {
        let encoded =
            MigrationBuilder::<calc_v1::Calculator, calc_v2::Calculator, u32, Binary>::encode_value(
                &i64::from(*state),
                minor,
            )
            .expect("encodes intercepted response");

        InterceptOutcome::RespondEnd(encoded)
    })
    .build();

    let ctx = MigrationContext {
        older_version: Version { major: 1, minor: 0 },
        native_version: Version { major: 2, minor: 0 },
    };
    let conn1 = factory(&ctx);
    let conn2 = factory(&ctx);

    let mut writer = typecast_binary::BinaryWriter::new();

    Encode::<Binary>::encode(&calc_v1::Add { a: 1, b: 2 }, &mut writer).unwrap();

    let add_bytes = writer.into_bytes();

    // First connection mutates its own state (100 -> 101).
    let mut reader = typecast_binary::BinaryReader::new(&add_bytes);
    let mut out = typecast_binary::BinaryWriter::new();
    let new_id = Migration::<Binary>::migrate(
        &conn1,
        MessageSegment::Message,
        duplex_core::Role::Provider,
        <calc_v1::Add as duplex_core::Message>::ID,
        &mut reader,
        &mut out,
    )
    .expect("conn1 migrates Add");

    assert_eq!(new_id, <calc_v2::Add<'static> as duplex_core::Message>::ID);

    let decoded1 = <calc_v2::Add<'static> as Decode<Binary>>::decode(
        &mut typecast_binary::BinaryReader::new(&out.into_bytes()),
    )
    .unwrap();

    assert_eq!(decoded1.terms.as_ref(), &[1, 2, 101]);

    // Second connection has independent state (200 -> 201).
    let mut reader2 = typecast_binary::BinaryReader::new(&add_bytes);
    let mut out2 = typecast_binary::BinaryWriter::new();

    Migration::<Binary>::migrate(
        &conn2,
        MessageSegment::Message,
        duplex_core::Role::Provider,
        <calc_v1::Add as duplex_core::Message>::ID,
        &mut reader2,
        &mut out2,
    )
    .expect("conn2 migrates Add");

    let decoded2 = <calc_v2::Add<'static> as Decode<Binary>>::decode(
        &mut typecast_binary::BinaryReader::new(&out2.into_bytes()),
    )
    .unwrap();

    assert_eq!(decoded2.terms.as_ref(), &[1, 2, 201]);

    // Intercepting legacy Reset returns each connection's isolated state directly.
    let outcome1 = Migration::<Binary>::intercept_message(
        &conn1,
        <calc_v1::Reset as duplex_core::Message>::ID,
        &[],
        0,
    );
    let InterceptOutcome::RespondEnd(reply_bytes) = outcome1 else {
        panic!("expected RespondEnd, got {outcome1:?}");
    };
    let reply_value =
        <i64 as Decode<Binary>>::decode(&mut typecast_binary::BinaryReader::new(&reply_bytes))
            .unwrap();

    assert_eq!(reply_value, 101);
}
