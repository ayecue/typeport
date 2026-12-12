use typedef_schema::{Field, Schema, TypeShape, Value};

use crate::declarations::owner::CsOwner;
use crate::syntax::text::{CsFieldName, CsLiteral, CsType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyForm {
    Mandatory,
    Optional,
    Nullable,
    OptionalNullable,
}

pub struct CsProperty<'s> {
    pub field: &'s Field,
    pub shape: TypeShape<'s>,
    pub default: Option<Value>,
    pub name: String,
    pub parameter: String,
    pub owner: CsOwner,
}

impl<'s> CsProperty<'s> {
    #[must_use]
    pub fn new(schema: &'s Schema, field: &'s Field, owner: &CsOwner) -> Self {
        Self {
            field,
            shape: schema.resolve_shape(&field.ty),
            default: schema.resolve_default(field),
            name: field.to_property_name(&owner.name),
            parameter: field.to_parameter_name(),
            owner: owner.clone(),
        }
    }

    #[must_use]
    pub fn form(&self) -> PropertyForm {
        Self::resolve_form(self.field)
    }

    #[must_use]
    pub fn resolve_form(field: &Field) -> PropertyForm {
        match (field.optional, field.ty.is_nullable()) {
            (false, false) => PropertyForm::Mandatory,
            (true, false) => PropertyForm::Optional,
            (false, true) => PropertyForm::Nullable,
            (true, true) => PropertyForm::OptionalNullable,
        }
    }

    #[must_use]
    pub fn format_value(&self, value: &Value) -> String {
        value.to_cs_literal_in(&self.shape, &self.owner)
    }

    #[must_use]
    pub fn inner(&self) -> &TypeShape<'s> {
        self.shape.non_null()
    }

    /// Lists, records and structs aren't C# compile-time constants.
    #[must_use]
    pub fn has_non_constant_default(&self) -> bool {
        matches!(
            self.default,
            Some(Value::List(_) | Value::Record(_) | Value::StructDefaults)
        )
    }

    #[must_use]
    pub fn is_omittable(&self) -> bool {
        self.field.optional || self.default.is_some()
    }

    #[must_use]
    pub fn format_type(&self) -> String {
        let inner = self.inner().to_cs_type();

        match self.form() {
            PropertyForm::Mandatory => inner,
            PropertyForm::Optional | PropertyForm::Nullable => format!("{inner}?"),
            PropertyForm::OptionalNullable => {
                format!("global::Typeport.Typedef.Core.Values.Optional<{inner}?>")
            }
        }
    }

    #[must_use]
    pub fn format_absent(&self) -> String {
        match (&self.default, self.form()) {
            (Some(value), PropertyForm::OptionalNullable) => format!(
                "new global::Typeport.Typedef.Core.Values.Optional<{}?>({})",
                self.inner().to_cs_type(),
                self.format_value(value)
            ),
            (Some(value), _) => self.format_value(value),
            (None, PropertyForm::OptionalNullable) => "default".to_owned(),
            (None, _) => "null".to_owned(),
        }
    }
}
