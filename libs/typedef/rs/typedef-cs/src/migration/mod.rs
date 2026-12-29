mod conversion;
mod methods;

use typedef_schema::{Direction, Name, TypeMigration, TypeShape};

use crate::syntax::code::CsCode;
use crate::syntax::text::CsText;

pub(crate) const MIGRATION_EXCEPTION: &str =
    "global::Typeport.Typedef.Core.Migration.MigrationException";
pub(crate) const OPTIONAL_TYPE: &str = "global::Typeport.Typedef.Core.Values.Optional";

pub struct CsMigrationBuilder<'s> {
    migration: &'s TypeMigration<'s>,
    older_alias: String,
    newer_alias: String,
}

impl<'s> CsMigrationBuilder<'s> {
    #[must_use]
    pub fn new(
        migration: &'s TypeMigration<'s>,
        older_alias: impl Into<String>,
        newer_alias: impl Into<String>,
    ) -> Self {
        Self {
            migration,
            older_alias: older_alias.into(),
            newer_alias: newer_alias.into(),
        }
    }

    #[must_use]
    pub fn migration(&self) -> &'s TypeMigration<'s> {
        self.migration
    }

    #[must_use]
    pub fn resolve_source_alias(&self, direction: Direction) -> &str {
        if direction.is_from_newer() {
            &self.newer_alias
        } else {
            &self.older_alias
        }
    }

    #[must_use]
    pub fn resolve_target_alias(&self, direction: Direction) -> &str {
        self.resolve_source_alias(direction.reverse())
    }

    #[must_use]
    pub fn qualify_type(&self, alias: &str, name: &str) -> String {
        format!("{alias}.{}", name.to_pascal_name())
    }

    #[must_use]
    pub fn format_shape(&self, alias: &str, shape: &TypeShape<'_>) -> String {
        match shape {
            TypeShape::Bool => "bool".to_owned(),
            TypeShape::Char => "int".to_owned(),
            TypeShape::String(..) => "string".to_owned(),
            TypeShape::Bytes(_) => "byte[]".to_owned(),
            TypeShape::Number(kind, _) => crate::CsNumber::to_cs_type(*kind).to_owned(),
            TypeShape::List(item, _) => format!(
                "global::System.Collections.Generic.IReadOnlyList<{}>",
                self.format_shape(alias, item)
            ),
            TypeShape::Record { key, value, .. } => format!(
                "global::System.Collections.Generic.IReadOnlyDictionary<{}, {}>",
                self.format_shape(alias, key),
                self.format_shape(alias, value)
            ),
            TypeShape::Nullable(inner) => format!("{}?", self.format_shape(alias, inner)),
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                self.qualify_type(alias, name)
            }
        }
    }

    #[must_use]
    pub fn format_field_type(
        &self,
        alias: &str,
        schema: &typedef_schema::Schema,
        field: &typedef_schema::Field,
    ) -> String {
        let inner = self.format_shape(alias, &schema.resolve_shape(field.ty.non_null()));

        match crate::CsProperty::resolve_form(field) {
            crate::PropertyForm::Mandatory => inner,
            crate::PropertyForm::Optional | crate::PropertyForm::Nullable => format!("{inner}?"),
            crate::PropertyForm::OptionalNullable => format!("{OPTIONAL_TYPE}<{inner}?>"),
        }
    }

    #[must_use]
    pub fn to_method_name(direction: Direction, newer: &str) -> String {
        let prefix = match direction {
            Direction::Up => "Up",
            Direction::Down => "Down",
        };

        format!("{prefix}{}", Name::from_pascal(newer).to_pascal())
    }

    #[must_use]
    pub fn to_field_method_name(
        direction: Direction,
        parent_path: &str,
        field_name: &str,
    ) -> String {
        let prefix = match direction {
            Direction::Up => "Up",
            Direction::Down => "Down",
        };
        let mut name = prefix.to_owned();

        for segment in parent_path.split('.') {
            name.push_str(&Name::from_pascal(segment).to_pascal());
        }

        name.push_str(&Name::from_snake(field_name).to_pascal());

        name
    }

    pub fn write_class(&self, code: &mut CsCode, name: &str, directions: &[Direction]) {
        code.write_block(format!("public abstract class {name}"), |code| {
            let mut first = true;

            for &direction in directions {
                let conversions = self.migration.resolve_all_conversions(direction);

                for conversion in &conversions {
                    if !first {
                        code.write_line("");
                    }

                    first = false;
                    self.write_conversion_methods(code, conversion);
                }
            }
        });
    }
}
