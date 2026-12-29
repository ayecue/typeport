use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::sensor_client;
use duplex_test_support::fixtures::sensor_client::Probe;
use duplex_test_support::fixtures::sensor_provider::{
    Calibrate, Kind, Position, Reading, Sensor, Shape, Silence, Station, StationNotification, Unit,
};
use duplex_test_support::{Memory, Recorder};
use typedef_core::{AsValueRef, FieldAccess, FieldMetadata, Metadata, Tag, TagValue, ValueRef};

use crate::support::tags::TagFixture;

#[test]
fn should_keep_the_tags_of_the_protocol_and_its_messages() {
    assert_eq!(Sensor::TAGS, [TagFixture::create_text_tag("origin", "lab")]);
    assert_eq!(
        <Reading<'_> as Metadata>::TAGS,
        [
            TagFixture::create_text_tag("origin", "probe"),
            Tag {
                name: "number",
                value: TagValue::Integer(34)
            }
        ]
    );
    assert_eq!(
        Calibrate::TAGS,
        [Tag {
            name: "number",
            value: TagValue::Integer(1000)
        }]
    );
    assert_eq!(Silence::TAGS, []);
}

#[test]
fn should_keep_the_tags_of_a_message_s_fields_in_their_order() {
    let fields: Vec<(&str, Vec<Tag>)> = TagFixture::create_sensor_sample()
        .fields()
        .iter()
        .map(|field| (field.name, field.tags.to_vec()))
        .collect();

    assert_eq!(
        fields,
        [
            (
                "value",
                vec![
                    TagFixture::create_text_tag("alias", "value"),
                    TagFixture::create_text_tag("alias", "measurement"),
                    Tag {
                        name: "weight",
                        value: TagValue::Float(0.5)
                    },
                ]
            ),
            (
                "station",
                vec![
                    Tag {
                        name: "recipient",
                        value: TagValue::Flag
                    },
                    Tag {
                        name: "offset",
                        value: TagValue::Integer(-3)
                    },
                ]
            ),
            (
                "labels",
                vec![Tag {
                    name: "sorted",
                    value: TagValue::Bool(true)
                }]
            ),
            ("position", vec![]),
            ("shape", vec![]),
            ("unit", vec![]),
            ("note", vec![]),
        ]
    );
    assert_eq!(
        FieldMetadata::find_by_tag(TagFixture::create_sensor_sample().fields(), "recipient")
            .map(|field| field.name),
        Some("station")
    );
}

#[test]
fn should_keep_the_tags_of_types_variants_and_members() {
    let kind = |member: &'static str, value: u32| Tag {
        name: "kind",
        value: TagValue::Member {
            name: member,
            value,
        },
    };

    assert_eq!(Position::TAGS, [kind("Plain", 0)]);
    assert_eq!(Shape::TAGS, [kind("Sum", 1)]);
    assert_eq!(Unit::TAGS, [kind("Plain", 0)]);
    assert_eq!(Kind::TAGS, []);

    let ValueRef::Member { name, value, tags } = Unit::Celsius.as_value_ref() else {
        panic!("a member reads as a member");
    };

    assert_eq!((name, value), ("Celsius", 1));
    assert_eq!(
        tags,
        [
            TagFixture::create_text_tag("alias", "celsius"),
            Tag {
                name: "marker",
                value: TagValue::Char('C')
            }
        ]
    );

    let ValueRef::Variant { name, tags, .. } = Shape::Point.as_value_ref() else {
        panic!("a variant reads as a variant");
    };

    assert_eq!(
        (name, tags),
        ("Point", &[TagFixture::create_text_tag("alias", "dot")][..])
    );
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "a float reads back exactly as it was written"
)]
fn should_read_a_message_s_fields_by_name() {
    let reading_value = TagFixture::create_sensor_sample();

    assert_eq!(
        reading_value
            .find_field("station")
            .and_then(|value| value.integer()),
        Some(3)
    );
    assert!(matches!(
        reading_value.find_field("note"),
        Some(ValueRef::Null)
    ));
    assert!(reading_value.find_field("missing").is_none());

    let Some(ValueRef::List(labels)) = reading_value.find_field("labels") else {
        panic!("a list reads as a list");
    };

    assert_eq!(labels[0].text(), Some("north"));

    let Some(ValueRef::Struct(position)) = reading_value.find_field("position") else {
        panic!("a struct reads as a struct");
    };

    assert!(matches!(position.find_field("down"), Some(ValueRef::Float(down)) if down == 2.0));

    let Some(ValueRef::Variant {
        name,
        fields,
        values,
        ..
    }) = reading_value.find_field("shape")
    else {
        panic!("a union reads as a variant");
    };

    assert_eq!(name, "Box");
    assert_eq!(fields[0].name, "width");
    assert_eq!(
        Tag::find(fields[0].tags, "recipient").map(|tag| tag.value),
        Some(TagValue::Flag)
    );
    assert_eq!(values[1].integer(), Some(5));
    assert_eq!(
        reading_value
            .find_field("unit")
            .and_then(|value| value.integer()),
        Some(7)
    );
}

#[test]
fn should_receive_every_notification_a_peer_handles_as_one_type() {
    let (records, record) = Recorder::create();
    let (probe, _station, queue) = Memory::configure_pair::<Probe, Station>(|station| {
        StationNotification::attach(station, record);
    });

    probe
        .send(&TagFixture::create_sensor_sample())
        .expect("the reading is sent");
    probe
        .send(&sensor_client::Silence {})
        .expect("the silence is sent");
    queue.deliver();

    let records = records.borrow();

    assert_eq!(
        *records,
        [
            StationNotification::Reading(BinaryCodec::convert_peer_value(
                &TagFixture::create_sensor_sample()
            )),
            StationNotification::Silence(Silence {})
        ]
    );
    assert_eq!(records[0].name(), "Reading");
    assert_eq!(records[0].tags(), <Reading<'_> as Metadata>::TAGS);
    assert_eq!(
        records[0]
            .find_field("value")
            .map(|value| format!("{value:?}")),
        Some("Float(1.5)".to_owned())
    );
}
