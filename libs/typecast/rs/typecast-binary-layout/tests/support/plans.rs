use typecast_binary_layout::{BinaryLayout, FieldsPlan, TypeContent};

pub struct PlanSupport;
impl PlanSupport {
    pub fn struct_fields<'s>(layout: &'s BinaryLayout<'s>, name: &str) -> &'s FieldsPlan<'s> {
        match &layout
            .find_type(name)
            .unwrap_or_else(|| panic!("type {name} is planned"))
            .content
        {
            TypeContent::Struct(fields) => fields,
            content => panic!("a struct plan, got {content:?}"),
        }
    }
}
