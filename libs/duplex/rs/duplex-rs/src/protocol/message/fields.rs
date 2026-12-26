use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::FieldsPlan;
use typecast_binary_layout_rs::{BinaryTypeMapper, Form};
use typedef_rs::FieldTypeMapper;
use typedef_schema::{Field, TypeShape, Value};

pub(super) struct MessageFieldTypeMapper<'a> {
    types: &'a BinaryTypeMapper<'a>,
    pub lifetime: Option<TokenStream2>,
}

impl<'a> MessageFieldTypeMapper<'a> {
    pub fn new(types: &'a BinaryTypeMapper<'a>, body: &FieldsPlan<'_>) -> Self {
        Self {
            types,
            lifetime: BinaryTypeMapper::has_borrowed_fields(body).then(|| quote!(<'a>)),
        }
    }

    pub fn form(&self) -> Form {
        if self.lifetime.is_some() {
            Form::Reference
        } else {
            Form::Value
        }
    }
}

impl<'a> FieldTypeMapper<'a> for MessageFieldTypeMapper<'a> {
    fn resolve_lifetime(&self, _: &[&'a Field]) -> Option<TokenStream2> {
        self.lifetime.clone()
    }

    fn map_field(&self, field: &'a Field) -> TokenStream2 {
        let shape = self.types.rust().resolve_shape(&field.ty);
        let ty = match self.form() {
            Form::Reference => self.types.map_cow_type(&shape),
            _ => self.types.rust().map_type(&shape),
        };

        self.types.rust().wrap_optional(field, ty)
    }

    fn map_default(&self, value: &Value, shape: &TypeShape<'_>) -> TokenStream2 {
        self.types.map_form_value(value, shape, self.form())
    }
}
