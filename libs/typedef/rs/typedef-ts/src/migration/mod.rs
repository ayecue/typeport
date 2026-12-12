mod conversion;
mod methods;

use std::cell::Cell;

use typedef_schema::{Direction, Name, TypeMigration};

use crate::ast::Ts;
use crate::type_mapper::TsTypeMapper;

const VALUE: &str = "value";
const UNUSED_VALUE: &str = "_value";
const ITEM: &str = "item";
const ENTRY: &str = "entry";
const OBJECT: &str = "Object";
const MAP: &str = "Map";
const ARRAY: &str = "Array";
const RANGE_ERROR: &str = "RangeError";
const REJECT_VALUE: &str = "rejectValue";
const DESCRIPTION: &str = "description";
const STRING: &str = "string";
const NEVER: &str = "never";

pub struct TsMigrationBuilder<'t, 'a> {
    ts: &'t Ts<'a>,
    migration: &'t TypeMigration<'t>,
    older: TsTypeMapper<'t, 'a>,
    newer: TsTypeMapper<'t, 'a>,
    is_reject_used: Cell<bool>,
}

impl<'t, 'a> TsMigrationBuilder<'t, 'a> {
    #[must_use]
    pub fn new(
        ts: &'t Ts<'a>,
        migration: &'t TypeMigration<'t>,
        older: &'t str,
        newer: &'t str,
    ) -> Self {
        Self {
            ts,
            migration,
            older: TsTypeMapper::new(ts).with_namespace(older),
            newer: TsTypeMapper::new(ts).with_namespace(newer),
            is_reject_used: Cell::new(false),
        }
    }

    #[must_use]
    pub fn resolve_source_types(&self, direction: Direction) -> &TsTypeMapper<'t, 'a> {
        if direction.is_from_newer() {
            &self.newer
        } else {
            &self.older
        }
    }

    #[must_use]
    pub fn resolve_target_types(&self, direction: Direction) -> &TsTypeMapper<'t, 'a> {
        self.resolve_source_types(direction.reverse())
    }

    #[must_use]
    pub fn to_method_name(direction: Direction, newer: &str) -> String {
        format!(
            "{}{}",
            direction.prefix(),
            Name::from_pascal(newer).to_pascal()
        )
    }
}
