use oxc_ast::ast::Statement;
use typedef_schema::{Schema, TypeOrigin};

use crate::ast::{Import, Ts};

#[derive(Default)]
pub struct TsImportTable {
    modules: Vec<(String, String)>,
}

struct ImportGroupTable<'t> {
    names: Vec<(&'t str, Vec<String>)>,
    namespaces: Vec<(String, &'t str)>,
}

impl TsImportTable {
    #[must_use]
    pub fn new(modules: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        Self {
            modules: modules
                .into_iter()
                .map(|(schema, source)| (schema.into(), source.into()))
                .collect(),
        }
    }

    #[must_use]
    pub fn generate_imports<'a>(&self, ts: &Ts<'a>, schema: &Schema) -> Vec<Statement<'a>> {
        let ImportGroupTable { names, namespaces } = self.group_items(schema);

        names
            .into_iter()
            .map(|(source, imported_names)| {
                let imports = imported_names
                    .into_iter()
                    .map(|name| Import {
                        name,
                        type_only: false,
                    })
                    .collect();

                ts.create_import(imports, source)
            })
            .chain(
                namespaces
                    .into_iter()
                    .map(|(alias, source)| ts.create_namespace_import(&alias, source)),
            )
            .collect()
    }

    #[must_use]
    pub fn generate_exports<'a>(&self, ts: &Ts<'a>, schema: &Schema) -> Vec<Statement<'a>> {
        let ImportGroupTable { names, namespaces } = self.group_items(schema);

        names
            .into_iter()
            .map(|(source, exported_names)| ts.create_export_from(&exported_names, source))
            .chain(
                namespaces
                    .into_iter()
                    .map(|(alias, source)| ts.create_namespace_export(&alias, source)),
            )
            .collect()
    }

    fn group_items(&self, schema: &Schema) -> ImportGroupTable<'_> {
        let import_items =
            schema
                .types()
                .iter()
                .filter_map(|declaration| {
                    Some((declaration.name.as_str(), declaration.origin.as_ref()?))
                })
                .chain(schema.constants().iter().filter_map(|constant| {
                    Some((constant.name.as_str(), constant.origin.as_ref()?))
                }));
        let mut names: Vec<(&str, Vec<String>)> = Vec::new();
        let mut namespaces: Vec<(String, &str)> = Vec::new();

        for (name, origin) in import_items {
            let source = self.find_source(origin);

            match name.split_once('.') {
                Some((alias, _)) => {
                    if !namespaces
                        .iter()
                        .any(|(existing_alias, _)| existing_alias == alias)
                    {
                        namespaces.push((alias.to_owned(), source));
                    }
                }
                None => match names
                    .iter_mut()
                    .find(|(existing_source, _)| *existing_source == source)
                {
                    Some((_, imported_names)) => imported_names.push(name.to_owned()),
                    None => names.push((source, vec![name.to_owned()])),
                },
            }
        }

        ImportGroupTable { names, namespaces }
    }

    fn find_source(&self, origin: &TypeOrigin) -> &str {
        let Some((_, source)) = self
            .modules
            .iter()
            .find(|(schema, _)| *schema == origin.schema)
        else {
            panic!(
                "the schema imports `{}`; pass the module declaring its types to TsImportTable",
                origin.schema
            );
        };

        source
    }
}
