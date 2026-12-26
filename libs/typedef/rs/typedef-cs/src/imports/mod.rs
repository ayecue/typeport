use typedef_schema::{Name, Schema};

use crate::syntax::code::CsCode;

#[derive(Default)]
pub struct CsNamespaceTable {
    namespaces: Vec<(String, String)>,
}

impl CsNamespaceTable {
    #[must_use]
    pub fn new(
        namespaces: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        Self {
            namespaces: namespaces
                .into_iter()
                .map(|(schema, namespace)| (schema.into(), namespace.into()))
                .collect(),
        }
    }

    #[must_use]
    pub fn find_namespace(&self, schema: &str) -> Option<&str> {
        self.namespaces
            .iter()
            .find(|(name, _)| name == schema)
            .map(|(_, namespace)| namespace.as_str())
            .filter(|namespace| !namespace.is_empty())
    }

    pub fn write_using_directives(&self, code: &mut CsCode, schema: &Schema) -> Result<(), String> {
        for directive in self.collect_directives(schema, "")? {
            code.write_line(directive);
        }

        Ok(())
    }

    pub fn namespace_directives(&self, schema: &Schema) -> Result<Vec<String>, String> {
        self.collect_directives(schema, "global::")
    }

    fn collect_directives(&self, schema: &Schema, prefix: &str) -> Result<Vec<String>, String> {
        let mut directives: Vec<String> = Vec::new();

        // The linked schema also contains declarations private to an import's own dependencies.
        for import in schema.imports() {
            if !schema
                .types()
                .iter()
                .filter_map(|ty| ty.origin.as_ref())
                .chain(
                    schema
                        .constants()
                        .iter()
                        .filter_map(|constant| constant.origin.as_ref()),
                )
                .any(|origin| origin.schema == import.name)
            {
                continue;
            }

            let Some(namespace) = self.find_namespace(&import.name) else {
                return Err(format!("missing C# namespace for import `{}`", import.name));
            };
            let directive = match &import.alias {
                Some(alias) => {
                    format!(
                        "using {} = {prefix}{namespace};",
                        Name::from_snake(alias).to_pascal()
                    )
                }
                None => format!("using {prefix}{namespace};"),
            };

            if !directives.contains(&directive) {
                directives.push(directive);
            }
        }

        Ok(directives)
    }
}
