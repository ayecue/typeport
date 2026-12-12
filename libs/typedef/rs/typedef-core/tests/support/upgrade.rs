use std::collections::BTreeMap;

use typedef_core::MigrationError;

use super::migration::{Migration, newer, older};

pub struct Upgrade;

impl Migration for Upgrade {
    fn up_sum(&self, value: older::Pair) -> Result<newer::Sum, MigrationError> {
        Ok(newer::Sum {
            terms: vec![value.a, value.b],
        })
    }

    fn down_channel(&self, value: newer::Channel) -> Result<older::Channel, MigrationError> {
        match value {
            newer::Channel::Screen => Ok(older::Channel::Screen),
            newer::Channel::Journal => Ok(older::Channel::Log),
            newer::Channel::Silent => Ok(older::Channel::Silent),
            newer::Channel::Remote => Err(MigrationError::new("1.x has no remote channel")),
        }
    }

    fn down_sum(&self, value: newer::Sum) -> Result<older::Pair, MigrationError> {
        match value.terms.as_slice() {
            &[a, b] => Ok(older::Pair { a, b }),
            _ => Err(MigrationError::new("1.x adds exactly two terms")),
        }
    }
}

pub fn create_world() -> older::World {
    older::World {
        seed: "test".to_owned(),
        port: 41000,
        limits: older::Limits {
            text_per_line: 80,
            tags_per_line: Some(4),
        },
        channels: vec![older::Channel::Screen, older::Channel::Log],
        aliases: BTreeMap::from([("ls".to_owned(), "dir".to_owned())]),
        output: Some(older::Output::File {
            path: "/log".to_owned(),
            append: true,
        }),
        history: Some(vec![
            older::Output::Text("hi".to_owned()),
            older::Output::Nothing,
        ]),
    }
}
