use std::collections::{BTreeMap, BTreeSet};

use typedef_schema::{Name, Payload, Schema, TypeKind, TypeRef, Variant};

use crate::CsText;

#[derive(Default)]
pub struct CsNameTable(BTreeSet<String>);

impl CsNameTable {
    pub fn for_schema<'a>(
        schema: &'a Schema,
        namespace: &str,
        has_codecs: bool,
        has_patterns: bool,
        payloads: impl Iterator<Item = &'a TypeRef>,
    ) -> Result<Self, String> {
        let mut names = Self::default();

        if has_patterns {
            names.insert("Patterns".to_owned())?;
        }

        if schema
            .constants()
            .iter()
            .any(|constant| constant.origin.is_none())
        {
            names.insert("Constants".to_owned())?;
        }

        let references = Self::collect_references(schema, payloads)?;

        for import in schema.imports() {
            if let Some(alias) = &import.alias {
                let alias = Name::from_snake(alias).to_pascal();

                if namespace.split('.').any(|part| part == alias) {
                    return Err(format!(
                        "C# alias `{alias}` conflicts with the namespace `{namespace}`"
                    ));
                }

                names.insert(alias)?;
            }
        }

        let mut imports = BTreeMap::<String, usize>::new();
        let mut dependencies = Vec::new();

        for declaration in schema.types() {
            let has_codec = has_codecs || matches!(declaration.kind, TypeKind::Enumeration(_));
            let symbols = std::iter::once(declaration.name.to_pascal_name())
                .chain(has_codec.then(|| declaration.name.to_codec_class_name()));

            if let Some(origin) = &declaration.origin {
                let alias = declaration.name.rsplit_once('.').map(|(alias, _)| alias);
                let direct = schema
                    .imports()
                    .iter()
                    .any(|import| import.name == origin.schema && import.alias.as_deref() == alias);
                let referenced = references.contains(declaration.name.as_str());

                if referenced && !direct {
                    return Err(format!(
                        "no direct C# namespace for `{}`; import `{}` directly",
                        declaration.name, origin.schema
                    ));
                }

                if alias.is_some() || !direct {
                    continue;
                }

                // A namespace import exposes every type, but a local declaration may hide an unused one.
                for name in symbols {
                    if referenced {
                        dependencies.push(name.clone());
                    }

                    *imports.entry(name).or_default() += 1;
                }
            } else {
                for name in symbols {
                    names.insert(name)?;
                }
            }
        }

        for name in dependencies {
            if imports[&name] > 1 {
                return Err(format!("ambiguous C# import `{name}`; use an alias"));
            }

            names.insert(name)?;
        }

        Ok(names)
    }

    fn collect_references<'a>(
        schema: &'a Schema,
        payloads: impl Iterator<Item = &'a TypeRef>,
    ) -> Result<BTreeSet<&'a str>, String> {
        let mut references = BTreeSet::new();

        for ty in payloads {
            Self::collect_type(&mut references, ty);
        }

        for declaration in schema.types() {
            if let TypeKind::Union(variants) = &declaration.kind {
                let payloads = Self::verify_union(schema, &declaration.name, variants)?;

                if declaration.origin.is_none() {
                    references.extend(payloads);
                }
            }

            if declaration.origin.is_some() {
                continue;
            }

            if let TypeKind::Struct { parent, .. } = &declaration.kind {
                if let Some(parent) = parent {
                    references.insert(parent.as_str());
                }

                for field in schema.resolve_struct_properties(declaration) {
                    Self::collect_type(&mut references, &field.ty);
                }
            }
        }

        for constant in schema
            .constants()
            .iter()
            .filter(|constant| constant.origin.is_none())
        {
            Self::collect_type(&mut references, &constant.ty);
        }

        for tag in schema.tags().iter().filter(|tag| tag.origin.is_none()) {
            if let Some(ty) = &tag.ty {
                Self::collect_type(&mut references, ty);
            }
        }

        Ok(references)
    }

    fn verify_union<'a>(
        schema: &'a Schema,
        name: &str,
        variants: &'a [Variant],
    ) -> Result<BTreeSet<&'a str>, String> {
        let mut references = BTreeSet::new();
        let mut members = Self::default();
        let (prefix, local) = name
            .rsplit_once('.')
            .map_or((String::new(), name), |(alias, local)| {
                (format!("{alias}."), local)
            });

        members.insert(local.to_pascal_name())?;
        members.insert("UnionType".to_owned())?;
        for variant in variants {
            let variant_name = variant.name.to_pascal_name();

            members.insert(variant_name.clone())?;

            match &variant.payload {
                Payload::Value(ty) => {
                    if variant_name == "Value" {
                        return Err(format!(
                            "the variant `Value` of `{name}` conflicts with its C# property"
                        ));
                    }

                    Self::collect_type(&mut references, ty);
                }
                Payload::Fields(fields) => {
                    for field in schema.flatten_fields(fields) {
                        Self::collect_type(&mut references, &field.ty);
                    }
                }
                Payload::Unit => {}
            }
        }

        // A nested variant shadows names in every payload. An aliased import only needs its alias in scope.
        for reference in &references {
            let relative = reference.strip_prefix(&prefix).unwrap_or(reference);
            let root = relative.split_once('.').map_or_else(
                || relative.to_pascal_name(),
                |(alias, _)| Name::from_snake(alias).to_pascal(),
            );

            if variants
                .iter()
                .any(|variant| variant.name.to_pascal_name() == root)
            {
                return Err(format!(
                    "the variant `{root}` of `{name}` shadows its payload type in C#; rename the variant or the type"
                ));
            }
        }

        Ok(references)
    }

    fn collect_type<'a>(references: &mut BTreeSet<&'a str>, ty: &'a TypeRef) {
        match ty {
            TypeRef::Declaration(name) => {
                references.insert(name);
            }
            TypeRef::Nullable(inner) | TypeRef::List(inner, _) => {
                Self::collect_type(references, inner);
            }
            TypeRef::Record { key, value, .. } => {
                Self::collect_type(references, key);
                Self::collect_type(references, value);
            }
            _ => {}
        }
    }

    pub fn insert(&mut self, name: String) -> Result<(), String> {
        if self.0.contains(&name) {
            return Err(format!("conflicting C# declaration `{name}`"));
        }

        self.0.insert(name);

        Ok(())
    }
}
