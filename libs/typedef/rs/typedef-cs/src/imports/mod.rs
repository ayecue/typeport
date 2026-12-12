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

    pub fn write_using_directives(&self, code: &mut CsCode, schema: &Schema) {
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
        let mut directives: Vec<String> = Vec::new();

        for (name, origin) in import_items {
            let Some((_, namespace)) = self
                .namespaces
                .iter()
                .find(|(schema_name, _)| *schema_name == origin.schema)
            else {
                panic!(
                    "the schema imports `{}`; pass the namespace declaring its types to CsNamespaceTable",
                    origin.schema
                );
            };
            let directive = match name.split_once('.') {
                Some((alias, _)) => {
                    format!(
                        "using {} = {namespace};",
                        Name::from_snake(alias).to_pascal()
                    )
                }
                None => format!("using {namespace};"),
            };

            if !directives.contains(&directive) {
                directives.push(directive);
            }
        }

        for directive in directives {
            code.write_line(directive);
        }
    }
}
