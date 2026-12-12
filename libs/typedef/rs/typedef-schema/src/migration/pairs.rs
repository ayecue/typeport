use super::{Direction, FieldAlignment, FillSource, VersionMigration};
use crate::error::DefinitionError;
use crate::model::{Field, Payload, Renamable, Schema, TypeDeclaration, TypeKind};

/// Items correspond by name or by the previous name the rules' renames give the newer item.
#[derive(Debug, Clone, Copy)]
pub struct TypeMigration<'s> {
    pub(crate) older: &'s Schema,
    pub(crate) newer: &'s Schema,
    pub(crate) rules: &'s VersionMigration,
}

impl<'s> TypeMigration<'s> {
    pub fn new(
        older: &'s Schema,
        newer: &'s Schema,
        rules: &'s VersionMigration,
    ) -> Result<Self, DefinitionError> {
        let migration = Self {
            older,
            newer,
            rules,
        };

        for declaration in newer.types() {
            match older.find_declaration(declaration.resolve_previous_name()) {
                Some(previous) => migration.verify_previous_names(previous, declaration)?,
                None => Self::verify_previous_item(declaration, "type", None::<&TypeDeclaration>)?,
            }
        }

        Ok(migration)
    }

    #[must_use]
    pub fn rules(&self) -> &'s VersionMigration {
        self.rules
    }

    #[must_use]
    pub fn find_fill(
        &self,
        direction: Direction,
        declaration: &str,
        field: &str,
    ) -> Option<&'s FillSource> {
        self.rules
            .find_rule_set(direction)
            .find_fill(&format!("{declaration}.{field}"))
    }

    /// Pairs by name or rename, else by the direction's `map` rule of `parent.item`.
    pub fn find_item_pair<'t, T: Renamable>(
        &self,
        direction: Direction,
        parent: &str,
        item: &T,
        targets: &'t [T],
    ) -> Option<&'t T> {
        Self::find_pair(direction, item, targets).or_else(|| {
            let target = self
                .rules
                .find_rule_set(direction)
                .find_map(&format!("{parent}.{}", item.name()))?;

            targets.iter().find(|candidate| candidate.name() == target)
        })
    }

    #[must_use]
    pub fn older(&self) -> &'s Schema {
        self.older
    }

    #[must_use]
    pub fn newer(&self) -> &'s Schema {
        self.newer
    }

    #[must_use]
    pub fn resolve_source(&self, direction: Direction) -> &'s Schema {
        if direction.is_from_newer() {
            self.newer
        } else {
            self.older
        }
    }

    #[must_use]
    pub fn resolve_target(&self, direction: Direction) -> &'s Schema {
        self.resolve_source(direction.reverse())
    }

    pub fn find_pair<'t, T: Renamable>(
        direction: Direction,
        item: &T,
        targets: &'t [T],
    ) -> Option<&'t T> {
        Self::find_pair_of(direction, item, targets.iter())
    }

    fn find_pair_of<'t, T: Renamable + 't>(
        direction: Direction,
        item: &impl Renamable,
        mut targets: impl Iterator<Item = &'t T>,
    ) -> Option<&'t T> {
        match direction {
            Direction::Up => targets.find(|target| target.resolve_previous_name() == item.name()),
            Direction::Down => targets.find(|target| target.name() == item.resolve_previous_name()),
        }
    }

    #[must_use]
    pub fn find_counterpart(
        &self,
        direction: Direction,
        name: &str,
    ) -> Option<&'s TypeDeclaration> {
        let source = self.resolve_source(direction).find_declaration(name)?;

        Self::find_pair_of(
            direction,
            source,
            self.resolve_target(direction).types().iter(),
        )
    }

    #[must_use]
    pub fn pair_fields<'f>(
        direction: Direction,
        from: &[&'f Field],
        to: &[&'f Field],
    ) -> FieldAlignment<'f> {
        let mut alignment = FieldAlignment::default();

        for &field in from {
            match Self::find_pair_of(direction, field, to.iter().copied()) {
                Some(pair) => alignment.pairs.push((field, pair)),
                None => alignment.source_only.push(field),
            }
        }

        alignment.target_only = to
            .iter()
            .copied()
            .filter(|field| {
                !alignment
                    .pairs
                    .iter()
                    .any(|(_, pair)| std::ptr::eq(*pair, *field))
            })
            .collect();

        alignment
    }

    fn verify_previous_names(
        &self,
        previous: &TypeDeclaration,
        declaration: &TypeDeclaration,
    ) -> Result<(), DefinitionError> {
        match (&previous.kind, &declaration.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let previous_fields = self.older.resolve_struct_fields(previous);

                for field in self.newer.resolve_struct_fields(declaration) {
                    Self::verify_previous_item(
                        field,
                        "field",
                        Self::find_pair(Direction::Down, &field, &previous_fields),
                    )?;
                }
            }
            (TypeKind::Union(previous_variants), TypeKind::Union(variants)) => {
                for variant in variants {
                    let pair = Self::find_pair(Direction::Down, variant, previous_variants);

                    Self::verify_previous_item(variant, "variant", pair)?;

                    if let (Some(Payload::Fields(previous_fields)), Payload::Fields(fields)) =
                        (pair.map(|pair| &pair.payload), &variant.payload)
                    {
                        for field in fields {
                            Self::verify_previous_item(
                                field,
                                "field",
                                Self::find_pair(Direction::Down, field, previous_fields),
                            )?;
                        }
                    }
                }
            }
            (TypeKind::Enumeration(previous_members), TypeKind::Enumeration(members)) => {
                for member in members {
                    Self::verify_previous_item(
                        member,
                        "member",
                        Self::find_pair(Direction::Down, member, previous_members),
                    )?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    fn verify_previous_item(
        item: &impl Renamable,
        kind: &str,
        pair: Option<impl Renamable>,
    ) -> Result<(), DefinitionError> {
        match (item.previous_name(), pair) {
            (Some(previous_name), None) => Err(DefinitionError::new(
                item.span(),
                format!(
                    "the migration pairs `{}` with the {kind} `{previous_name}`, which the previous major doesn't declare",
                    item.name()
                ),
            )),
            _ => Ok(()),
        }
    }
}
