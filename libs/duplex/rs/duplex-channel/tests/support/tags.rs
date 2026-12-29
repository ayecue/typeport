use duplex_test_support::fixtures::sensor_client::{Position, Reading, Shape, Unit};
use typedef_core::{Tag, TagValue};

pub struct TagFixture;

impl TagFixture {
    pub fn create_sensor_sample() -> Reading<'static> {
        Reading {
            value: 1.5,
            station: 3,
            labels: vec!["north".to_owned()].into(),
            position: Position {
                across: 1.0,
                down: 2.0,
            },
            shape: Shape::Box {
                width: 4,
                height: 5,
            },
            unit: Unit::Kelvin,
            note: None,
        }
    }

    pub fn create_text_tag(name: &'static str, text: &'static str) -> Tag {
        Tag {
            name,
            value: TagValue::Text(text),
        }
    }
}
