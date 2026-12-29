use std::collections::BTreeMap;

use super::collision;

pub struct CollisionFixture;

impl CollisionFixture {
    pub fn create_collision_result() -> collision::Result {
        collision::Result {
            value: collision::Value {
                amount: 3,
                label: "three".to_owned(),
                tags: vec!["a".to_owned(), "b".to_owned()],
            },
            error: Some(collision::Error::Invalid {
                reason: "late".to_owned(),
            }),
            text: collision::String {
                text: "short".to_owned(),
                mode: collision::Binary::Off,
            },
            option: collision::Option {
                choice: Some(collision::Binary::On),
                value: Some(collision::Value::default()),
            },
            counts: BTreeMap::from([("one".to_owned(), 1)]),
        }
    }
}
