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
const BIGINT: &str = "BigInt";
const NUMBER: &str = "Number";
const RANGE_ERROR: &str = "RangeError";
const REJECT_VALUE: &str = "rejectValue";
const NARROW_NUMBER: &str = "narrowNumber";
const NARROW_BIGINT: &str = "narrowBigInt";
const NARROW_NUMBER_TO_BIGINT: &str = "narrowNumberToBigInt";
const NARROW_BIGINT_TO_NUMBER: &str = "narrowBigIntToNumber";
const DESCRIPTION: &str = "description";
const MIN: &str = "min";
const MAX: &str = "max";
const STRING: &str = "string";
const NEVER: &str = "never";

pub struct TsMigrationBuilder<'t, 'a> {
    ts: &'t Ts<'a>,
    migration: &'t TypeMigration<'t>,
    older: TsTypeMapper<'t, 'a>,
    newer: TsTypeMapper<'t, 'a>,
    is_reject_used: Cell<bool>,
    is_narrow_number_used: Cell<bool>,
    is_narrow_bigint_used: Cell<bool>,
    is_narrow_number_to_bigint_used: Cell<bool>,
    is_narrow_bigint_to_number_used: Cell<bool>,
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
            is_narrow_number_used: Cell::new(false),
            is_narrow_bigint_used: Cell::new(false),
            is_narrow_number_to_bigint_used: Cell::new(false),
            is_narrow_bigint_to_number_used: Cell::new(false),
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

    #[must_use]
    pub fn to_field_method_name(
        direction: Direction,
        parent_path: &str,
        field_name: &str,
    ) -> String {
        let mut name = direction.prefix().to_owned();

        for segment in parent_path.split('.') {
            name.push_str(&Name::from_pascal(segment).to_pascal());
        }

        name.push_str(&Name::from_snake(field_name).to_pascal());

        name
    }
}
