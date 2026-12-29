use std::collections::HashMap;

use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Payload, TypeDeclaration, TypeKind, TypeRef};

enum Visit<'a> {
    Enter(&'a TypeDeclaration),
    Exit(&'a str),
}

enum State {
    Active,
    Complete,
}

impl<'a> SchemaCheck<'a> {
    pub(super) fn verify_self_containment(&self) -> Result<(), DefinitionError> {
        let mut states = HashMap::with_capacity(self.types.len());
        let mut visits = Vec::new();

        for root in self.schema.types() {
            visits.push(Visit::Enter(root));
            while let Some(visit) = visits.pop() {
                let declaration = match visit {
                    Visit::Exit(name) => {
                        states.insert(name, State::Complete);
                        continue;
                    }
                    Visit::Enter(declaration) => declaration,
                };
                let name = declaration.name.as_str();

                match states.get(name) {
                    Some(State::Complete) => continue,
                    Some(State::Active) => {
                        return Err(DefinitionError::new(
                            declaration.span,
                            format!(
                                "the type `{name}` contains itself; wrap the reference in a `list` or `record`"
                            ),
                        ));
                    }
                    None => {}
                }

                states.insert(name, State::Active);
                visits.push(Visit::Exit(name));
                self.schedule_fields(declaration, &mut visits);
            }
        }

        Ok(())
    }

    /// Push in reverse order so the first diagnostic follows declaration and field order.
    fn schedule_fields(&self, declaration: &'a TypeDeclaration, visits: &mut Vec<Visit<'a>>) {
        let mut schedule = |ty: &TypeRef| {
            // Lists and records may contain their own declaration.
            if let TypeRef::Declaration(name) = ty.non_null()
                && let Some(inner) = self.types.get(name.as_str())
            {
                visits.push(Visit::Enter(inner));
            }
        };

        match &declaration.kind {
            TypeKind::Struct { .. } => {
                for field in self
                    .schema
                    .resolve_struct_fields(declaration)
                    .into_iter()
                    .rev()
                {
                    schedule(&field.ty);
                }
            }
            TypeKind::Union(variants) => {
                for variant in variants.iter().rev() {
                    match &variant.payload {
                        Payload::Unit => {}
                        Payload::Value(ty) => schedule(ty),
                        Payload::Fields(fields) => {
                            for field in fields.iter().rev() {
                                schedule(&field.ty);
                            }
                        }
                    }
                }
            }
            TypeKind::Enumeration(_) => {}
        }
    }
}
