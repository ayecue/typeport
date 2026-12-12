use typecast_binary_layout::FieldPlan;
use typedef_cs::{CsOwner, CsProperty};
use typedef_schema::Schema;

pub struct Property<'f, 'd> {
    pub plan: &'f FieldPlan<'d>,
    pub cs: CsProperty<'d>,
}

impl<'f, 'd> Property<'f, 'd> {
    pub fn new(schema: &'d Schema, plan: &'f FieldPlan<'d>, owner: &CsOwner) -> Self {
        Self {
            plan,
            cs: CsProperty::new(schema, plan.field, owner),
        }
    }
}
