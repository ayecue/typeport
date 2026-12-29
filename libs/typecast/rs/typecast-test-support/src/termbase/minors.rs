use typecast_core::{Codec, Decode, Encode};
use typecast_termbase::{Error, Termbase};

#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "minors.generated.rs"]
mod schema;

pub use schema::*;

pub const MINOR_0_TEXT: &str = "2,0,1,-2,1,3,4,1,1,0,4,0,1,1,5,6|a~tb";
pub const MINOR_1_TEXT: &str =
    "3,0,1,-2,-9,5,1,3,4,7,2,2,0,0,1,16384,2,0,4,0,0,5,9,0,0,1,4,1,5,6,7,0,1,3|a~tbotherhot";

pub fn encode_at<T: Encode<Termbase>>(value: &T, minor: u16) -> Result<String, Error> {
    let mut writer = Termbase::create_writer(Vec::new(), minor);

    value.encode(&mut writer)?;

    Ok(String::from_utf8(Termbase::into_bytes(writer)).expect("text"))
}

pub fn decode_at<T: Decode<Termbase>>(text: &str, minor: u16) -> Result<T, Error> {
    let mut reader = Termbase::create_reader(text.as_bytes(), minor, false);
    let value = T::decode(&mut reader)?;

    Termbase::verify_end(&reader)?;

    Ok(value)
}

pub fn create_point(x: i32, y: i32) -> Point {
    Point { x, y, z: 7 }
}

pub fn create_minor_0_sample() -> Sample {
    Sample {
        shapes: vec![
            Shape::Dot {
                at: create_point(1, -2),
                size: 1,
            },
            Shape::Mark {
                at: create_point(3, 4),
                side: Side::Bottom,
            },
        ],
        reports: vec![Report::Status {
            note: Note {
                title: "a~b".to_owned(),
                side: Side::Top,
                is_wide: true,
                heading: "a~b".to_owned(),
                rank: 2,
                count: 3,
                tags: vec!["new".to_owned()],
                limit: None,
            },
            points: vec![create_point(5, 6)],
            level: Side::Bottom,
        }],
    }
}

pub fn create_minor_1_sample() -> Sample {
    Sample {
        shapes: vec![
            Shape::Dot {
                at: Point { x: 1, y: -2, z: -9 },
                size: 5,
            },
            Shape::Mark {
                at: create_point(3, 4),
                side: Side::Left,
            },
            Shape::Ring {
                at: Point { x: 0, y: 0, z: 1 },
                radius: 16384,
            },
        ],
        reports: vec![
            Report::Status {
                note: Note {
                    title: "a~b".to_owned(),
                    side: Side::Top,
                    is_wide: false,
                    heading: "other".to_owned(),
                    rank: 9,
                    count: 0,
                    tags: Vec::new(),
                    limit: Some(4),
                },
                points: vec![create_point(5, 6)],
                level: Side::Top,
            },
            Report::Alert {
                message: "hot".to_owned(),
            },
        ],
    }
}
