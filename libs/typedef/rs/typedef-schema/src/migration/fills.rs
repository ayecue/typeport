use super::{Direction, FillSource, TypeMigration};
use crate::model::{Field, TypeShape};

impl TypeMigration<'_> {
    /// The source fields a copy or map reads are those the struct or variant converts from.
    #[must_use]
    pub fn is_valid_fill(
        &self,
        direction: Direction,
        fill: &FillSource,
        field: &Field,
        source_fields: &[&Field],
    ) -> bool {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );
        let find_source = |name: &str| source_fields.iter().find(|field| field.name == name);

        match fill {
            FillSource::Constant(literal) => target.resolve_value(literal, &field.ty).is_ok(),
            FillSource::Copy(name) => find_source(name).is_some_and(|source_field| {
                source_field.optional == field.optional
                    && self.is_convertible(
                        direction,
                        &source.resolve_shape(&source_field.ty),
                        &target.resolve_shape(&field.ty),
                    )
            }),
            FillSource::Map {
                field: name,
                values,
            } => find_source(name).is_some_and(|source_field| {
                matches!(
                    source.resolve_shape(&source_field.ty),
                    TypeShape::Bool | TypeShape::Enumeration(_)
                ) && values.iter().all(|(from, to)| {
                    source.resolve_value(from, &source_field.ty).is_ok()
                        && target.resolve_value(to, &field.ty).is_ok()
                })
            }),
        }
    }
}
