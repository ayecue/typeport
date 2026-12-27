#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/conversion.generated.rs"]
pub mod conversion;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/declarations.generated.rs"]
pub mod declarations;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/migration.generated.rs"]
pub mod migration;
pub mod task;
pub mod upgrade;

use typedef_core::{Pattern, Tag, TagValue, Validation};

pub struct RuleConversion;

impl conversion::Migration for RuleConversion {}

/// `[a-z]+`: state 1 starts, state 2 accepts.
pub static LOWERCASE: Pattern = Pattern {
    classes: LOWERCASE_CLASSES,
    start: 1,
    base: &[0, 0, 1],
    next: &[2, 2],
    owner: &[1, 2],
    acceptance: &[false, false, true],
};

const LOWERCASE_CLASSES: [u8; 256] = {
    let mut classes = [1; 256];
    let mut byte = b'a';

    while byte <= b'z' {
        classes[byte as usize] = 0;
        byte += 1;
    }

    classes
};

pub const NAME: Validation = Validation::Length {
    min: 1,
    max: 8,
    pattern: Some(&LOWERCASE),
};

pub const SCORE: Validation = Validation::Integer { min: 0, max: 100 };

pub const SCORES: Validation = Validation::Items {
    min: 0,
    max: 3,
    item: &SCORE,
};

pub const SCORED_NAMES: Validation = Validation::Entries {
    min: 0,
    max: 3,
    key: &NAME,
    value: &SCORE,
};

pub const RANGE: Tag = Tag {
    name: "range",
    value: TagValue::Integer(5),
};

pub const HIDDEN: Tag = Tag {
    name: "hidden",
    value: TagValue::Flag,
};
