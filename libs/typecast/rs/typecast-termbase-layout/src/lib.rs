mod error;
mod fields;
mod types;

pub use error::LayoutError;
pub use fields::{FieldPlan, FieldsPlan};
use typedef_schema::{
    AdditionTable, Field, NumberKind, Payload, Schema, TypeDeclaration, TypeKind, TypeRef,
};
pub use types::{MemberPlan, TypeContent, TypePlan, VariantPlan};

#[derive(Debug, Clone, PartialEq)]
pub struct TermbaseLayout<'s> {
    schema: &'s Schema,
    types: Vec<TypePlan<'s>>,
}

impl<'s> TermbaseLayout<'s> {
    pub const UNIT_LIST_TAG: &'static str = "unit_list";

    pub fn new(schema: &'s Schema, additions: &'s AdditionTable) -> Result<Self, LayoutError> {
        for declaration in schema.types() {
            if declaration.origin.is_some() {
                return Err(LayoutError::new(format!(
                    "the type `{}` of another schema",
                    declaration.name
                )));
            }

            for (owner, fields) in Self::collect_owners(schema, declaration) {
                for field in fields {
                    Self::check_field(&owner, field, additions)?;
                }
            }
        }

        let types = schema
            .types()
            .iter()
            .map(|declaration| TypePlan::new(schema, additions, declaration))
            .collect::<Result<_, _>>()?;

        Ok(Self { schema, types })
    }

    #[must_use]
    pub fn schema(&self) -> &'s Schema {
        self.schema
    }

    #[must_use]
    pub fn types(&self) -> &[TypePlan<'s>] {
        &self.types
    }

    #[must_use]
    pub fn find_type(&self, name: &str) -> Option<&TypePlan<'s>> {
        self.types.iter().find(|plan| plan.name() == name)
    }

    /// # Panics
    ///
    /// When the schema has no struct `name`.
    #[must_use]
    pub fn find_struct_fields(&self, name: &str) -> &FieldsPlan<'s> {
        match self.find_type(name).map(|plan| &plan.content) {
            Some(TypeContent::Struct(fields)) => fields,
            _ => panic!("the schema has no struct `{name}`"),
        }
    }

    fn collect_owners(
        schema: &'s Schema,
        declaration: &'s TypeDeclaration,
    ) -> Vec<(String, Vec<&'s Field>)> {
        match &declaration.kind {
            TypeKind::Struct { .. } => vec![(
                declaration.name.clone(),
                schema.resolve_struct_fields(declaration),
            )],
            TypeKind::Union(variants) => variants
                .iter()
                .map(|variant| {
                    let fields = match &variant.payload {
                        Payload::Fields(fields) => fields.iter().collect(),
                        Payload::Unit | Payload::Value(_) => Vec::new(),
                    };

                    (format!("{}.{}", declaration.name, variant.name), fields)
                })
                .collect(),
            TypeKind::Enumeration(_) => Vec::new(),
        }
    }

    fn check_field(
        owner: &str,
        field: &'s Field,
        additions: &AdditionTable,
    ) -> Result<(), LayoutError> {
        let path = format!("`{owner}.{}`", field.name);

        if field.optional {
            return Err(LayoutError::new(format!("the optional field {path}")));
        }

        if field.flatten {
            return Err(LayoutError::new(format!("the flattened field {path}")));
        }

        let since = additions.resolve_field_minor(field);

        if since > 0 && field.default.is_none() && field.fill.is_none() {
            return Err(LayoutError::new(format!(
                "the field {path} of minor {since} without a default or a fill"
            )));
        }

        if field.tags.has(Self::UNIT_LIST_TAG) && !Self::is_unit_list(&field.ty) {
            return Err(LayoutError::new(format!(
                "`@{}` on {path}, which isn't a list of u8, u16 or u32",
                Self::UNIT_LIST_TAG
            )));
        }

        Self::check_type(&path, &field.ty)
    }

    fn is_unit_list(ty: &TypeRef) -> bool {
        matches!(
            ty,
            TypeRef::List(item, length)
                if length.is_any()
                    && matches!(
                        **item,
                        TypeRef::Number(NumberKind::U8 | NumberKind::U16 | NumberKind::U32, ref bounds)
                            if bounds.is_any()
                    )
        )
    }

    fn check_type(path: &str, ty: &TypeRef) -> Result<(), LayoutError> {
        if ty.has_requirements() {
            return Err(LayoutError::new(format!("the requirements of {path}")));
        }

        match ty {
            TypeRef::Number(NumberKind::F32 | NumberKind::Fixed32 | NumberKind::Fixed64, _) => Err(
                LayoutError::new(format!("the number type of {path}; use integers or f64")),
            ),
            TypeRef::Bool | TypeRef::String(..) | TypeRef::Declaration(_) | TypeRef::Number(..) => {
                Ok(())
            }
            TypeRef::List(item, _) | TypeRef::Nullable(item) => Self::check_type(path, item),
            TypeRef::Char => Err(LayoutError::new(format!("the char of {path}"))),
            TypeRef::Bytes(_) => Err(LayoutError::new(format!("the bytes of {path}"))),
            TypeRef::Record { .. } => Err(LayoutError::new(format!("the record of {path}"))),
        }
    }
}
