use typedef_schema::{Field, Schema};

use crate::declarations::property::{CsProperty, PropertyForm};
use crate::syntax::text::{CsFieldName, CsType};

/// In C#, a property hides the type of the same name in its class unless the property has exactly that type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsOwner {
    pub name: String,
    shadowed_type_names: Vec<String>,
}

impl CsOwner {
    #[must_use]
    pub fn new<'f>(
        schema: &Schema,
        name: String,
        fields: impl IntoIterator<Item = &'f Field>,
    ) -> Self {
        let shadowed_type_names = fields
            .into_iter()
            .filter_map(|field| {
                let property = field.to_property_name(&name);
                let shape = schema.resolve_shape(&field.ty);
                let is_own_type = CsProperty::resolve_form(field) == PropertyForm::Mandatory
                    && shape.to_cs_type() == property;

                (!is_own_type).then_some(property)
            })
            .collect();

        Self {
            name,
            shadowed_type_names,
        }
    }

    #[must_use]
    pub fn hides_type(&self, name: &str) -> bool {
        self.shadowed_type_names
            .iter()
            .any(|property| property == name)
    }
}
