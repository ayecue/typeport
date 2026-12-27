use oxc_ast::ast::{Expression, TSType};
use typedef_schema::{Name, Schema, TypeKind};

use super::Ts;

const GLOBAL_OBJECT: &str = "globalThis";

impl<'a> Ts<'a> {
    pub fn reserve_name(&self, name: impl Into<String>) {
        self.names.borrow_mut().insert(name.into());
    }

    pub fn reserve_schema_names(&self, schema: &Schema) {
        let reserve = |name: &str| {
            self.reserve_name(
                name.split_once('.')
                    .map_or(name, |(namespace, _)| namespace),
            );
        };

        for constant in schema.constants() {
            reserve(&constant.name);
        }

        for declaration in schema.types() {
            reserve(&declaration.name);
            // Generated methods inside a namespace also see its variants and enum members.
            if declaration.origin.is_none() {
                match &declaration.kind {
                    TypeKind::Struct { .. } => {}
                    TypeKind::Union(variants) => {
                        for variant in variants {
                            reserve(&variant.name);
                        }
                    }
                    TypeKind::Enumeration(members) => {
                        for member in members {
                            reserve(&member.name);
                        }
                    }
                }
            }
        }
    }

    pub fn allocate_name(&self, initial_name: &str) -> String {
        let mut names = self.names.borrow_mut();

        if names.insert(initial_name.to_owned()) {
            return initial_name.to_owned();
        }

        let base = format!("{}{initial_name}", self.alias_prefix);
        let mut candidate = base.clone();
        let mut suffix = 2;

        while !names.insert(candidate.clone()) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }

        candidate
    }

    /// Locals and parameters of generated methods can have the name of an import alias, so generated code refers to the
    /// alias by a private binding.
    pub(crate) fn bind_alias(&self, alias: &str) -> &'a str {
        let mut bindings = self.alias_bindings.borrow_mut();

        if let Some((_, binding)) = bindings.iter().find(|(alias_name, _)| alias_name == alias) {
            return binding;
        }

        let initial_name = format!(
            "{}{}",
            self.alias_prefix,
            Name::from_snake(alias).to_pascal()
        );
        let binding = self.allocate_text(&self.allocate_name(&initial_name));

        bindings.push((alias.to_owned(), binding));

        binding
    }

    #[must_use]
    pub fn resolve_declared_name(&self, name: &str) -> String {
        match name.split_once('.') {
            Some((alias, member)) => format!("{}.{member}", self.bind_alias(alias)),
            None => name.to_owned(),
        }
    }

    #[must_use]
    pub fn is_reserved(&self, name: &str) -> bool {
        self.names.borrow().contains(name)
    }

    pub fn create_global(&self, name: &str) -> Expression<'a> {
        self.create_path(&self.resolve_global(name))
    }

    pub fn create_global_type(&self, name: &str, arguments: Vec<TSType<'a>>) -> TSType<'a> {
        self.create_type(&self.resolve_global(name), arguments)
    }

    fn resolve_global(&self, name: &str) -> String {
        if self.is_reserved(name) {
            format!("{GLOBAL_OBJECT}.{name}")
        } else {
            name.to_owned()
        }
    }
}
