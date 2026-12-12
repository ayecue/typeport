use std::collections::BTreeMap;
use std::fmt::Debug;

use duplex_test_support::binary::{decode, encode_bytes, encode_bytes_at_minor};
use duplex_test_support::fixtures::calculator_provider::{Phase, Progress, Quotient, Step};
use duplex_test_support::fixtures::layouts::{
    CharacterLayout, DefaultLayout, EntryLayout, Example, Flags, Keyword, KeywordLayout,
    LabelLayout, NumberLayout, Options, PrintLayout, Raw, Shape, Signal, SignalLayout,
};
use typecast_binary::Binary;
use typecast_core::{Decode, Encode};
use typedef_core::{Bytes, Fixed32, Fixed64};

use crate::support::create_log;

pub const BATCH: &str = "notificationBatch";

pub const ALIASED_BATCH: &str = "aliasedBatch";

pub const FAILURE_BATCH: &str = "failureBatch";

pub const OPEN_BATCH: &str = "openBatch";

pub const MALFORMED_TEXT_BODY: &str = "malformedTextBody";

pub fn verify_round_trip<T: Encode<Binary> + Decode<Binary> + PartialEq + Debug>(value: &T) {
    assert_eq!(decode::<T>(&encode_bytes(value)).as_ref(), Ok(value));
}

#[expect(clippy::option_option, reason = "the note is optional and nullable")]
pub fn create_progress(note: Option<Option<&str>>) -> Progress<'static> {
    Progress {
        phase: Phase::Active,
        done_share: Some(0.75),
        steps: vec![
            Step {
                name: "exact".to_owned(),
                result: Some(Quotient::Exact { value: 2 }),
                duration: None,
            },
            Step {
                name: "remainder".to_owned(),
                result: Some(Quotient::WithRemainder {
                    value: 3,
                    remainder: 1,
                }),
                duration: None,
            },
            Step {
                name: "waiting".to_owned(),
                result: None,
                duration: None,
            },
        ]
        .into(),
        counts: BTreeMap::from([("done".to_owned(), 2), ("total".to_owned(), 3)]),
        note: note.map(|note| note.map(|note| note.to_owned().into())),
        eta: None,
    }
}

pub fn create_layout_values() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("defaults", encode_bytes(&DefaultLayout::default())),
        (
            "defaultsOfMinor0",
            encode_bytes_at_minor(&DefaultLayout::default(), 0),
        ),
        ("example", encode_bytes(&create_example())),
        (
            "numbers",
            encode_bytes(&NumberLayout {
                u8: 255,
                u16: 65_535,
                u32: 4_000_000_000,
                u64: 9_007_199_254_740_991,
                i8: -128,
                i16: -32_768,
                i32: -2_147_483_648,
                i64: -9_007_199_254_740_991,
                f32: -1.25,
                f64: 0.1,
            }),
        ),
        ("flags", encode_bytes(&create_flags())),
        ("otherFlags", encode_bytes(&create_other_flags())),
        (
            "characters",
            encode_bytes(&CharacterLayout {
                letter: 'é',
                letters: vec![Some('a'), None, Some('😀')],
            }),
        ),
        ("printed", encode_bytes(&create_print_layout())),
        ("point", encode_bytes(&create_shapes()[0])),
        ("circle", encode_bytes(&create_shapes()[1])),
        ("rectangle", encode_bytes(&create_shapes()[2])),
        ("keywords", encode_bytes(&create_keywords())),
        ("raw", encode_bytes(&create_raw())),
        ("signals", encode_bytes(&create_signals())),
        ("entries", encode_bytes(&create_entries())),
        (
            "label",
            encode_bytes(&LabelLayout {
                text: "test".to_owned(),
                count: 300,
                flag: true,
                label: "a".to_owned(),
            }),
        ),
    ]
}

pub fn create_example() -> Example {
    Example {
        text: "test".to_owned(),
        count: 300,
        flag: true,
    }
}

pub fn create_flags() -> Flags {
    Flags {
        first: true,
        maybe: Some(true),
        nullable: None,
        either: Some(None),
        text: Some(Some("t".to_owned())),
        second: false,
        third: true,
        fourth: true,
    }
}

pub fn create_other_flags() -> Flags {
    Flags {
        first: false,
        maybe: None,
        nullable: Some(false),
        either: Some(Some(true)),
        text: None,
        second: true,
        third: false,
        fourth: false,
    }
}

pub fn create_print_layout() -> PrintLayout {
    PrintLayout {
        text: "a".to_owned(),
        options: Options {
            new_line: true,
            replace: false,
        },
    }
}

pub fn create_shapes() -> [Shape; 3] {
    [
        Shape::Point,
        Shape::Circle(0.5),
        Shape::Rectangle {
            width: 2,
            height: 3,
            filled: true,
        },
    ]
}

pub fn create_keywords() -> KeywordLayout {
    KeywordLayout {
        r#type: Keyword::Match,
        r#match: vec![Keyword::Type],
    }
}

pub fn create_raw() -> Raw {
    Raw {
        hash: Fixed32(0xdead_beef),
        seed: Fixed64((1 << 40) + 5),
        data: Bytes(vec![1, 2, 3]),
        chunks: vec![Bytes(Vec::new()), Bytes(vec![255])],
    }
}

pub fn create_signals() -> SignalLayout {
    SignalLayout {
        first: Signal::Kill,
        all: vec![Signal::Hang, Signal::Kill],
    }
}

pub fn create_entries() -> EntryLayout {
    EntryLayout {
        names: BTreeMap::from([
            (Signal::Hang, "hang".to_owned()),
            (Signal::Kill, "kill".to_owned()),
        ]),
        counts: BTreeMap::from([("ab".to_owned(), 3)]),
    }
}

pub fn create_body_values() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("logBody", encode_bytes(&create_log("adding"))),
        (
            "progressBody",
            encode_bytes(&create_progress(Some(Some("almost")))),
        ),
        ("progressAbsentBody", encode_bytes(&create_progress(None))),
        (
            "progressNullBody",
            encode_bytes(&create_progress(Some(None))),
        ),
    ]
}
