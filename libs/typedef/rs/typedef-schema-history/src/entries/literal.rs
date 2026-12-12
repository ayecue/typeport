use serde_json::{Value as Json, json};
use typedef_schema_definition::Literal;

/// Codec-neutral literal values stored without schema source text.
pub struct LiteralData;

impl LiteralData {
    #[must_use]
    pub fn encode(literal: &Literal) -> Json {
        match literal {
            Literal::Null => json!([0]),
            Literal::Bool(value) => json!([1, value]),
            Literal::Number(digits) => json!([2, digits]),
            Literal::Text(text) => json!([3, text]),
            Literal::Name(name) => json!([4, name]),
            Literal::List(items) => {
                let mut values = vec![Json::from(5)];

                values.extend(items.iter().map(Self::encode));

                Json::Array(values)
            }
            Literal::Map(entries) => {
                let mut values = vec![Json::from(6)];

                for (key, value) in entries {
                    values.push(Self::encode(key));
                    values.push(Self::encode(value));
                }

                Json::Array(values)
            }
        }
    }

    #[must_use]
    pub fn decode(json: &Json) -> Option<Literal> {
        let items = json.as_array()?;
        let kind = items.first()?.as_u64()?;
        let item = |index: usize| items.get(index).unwrap_or(&Json::Null);
        let text = |index: usize| item(index).as_str().map(str::to_owned);

        match kind {
            0 if items.len() == 1 => Some(Literal::Null),
            1 if items.len() == 2 => Some(Literal::Bool(item(1).as_bool()?)),
            2 if items.len() == 2 => Some(Literal::Number(text(1)?)),
            3 if items.len() == 2 => Some(Literal::Text(text(1)?)),
            4 if items.len() == 2 => Some(Literal::Name(text(1)?)),
            5 => items[1..]
                .iter()
                .map(Self::decode)
                .collect::<Option<Vec<_>>>()
                .map(Literal::List),
            6 if items.len() % 2 == 1 => {
                let mut entries = Vec::new();

                for pair in items[1..].as_chunks::<2>().0 {
                    entries.push((Self::decode(&pair[0])?, Self::decode(&pair[1])?));
                }

                Some(Literal::Map(entries))
            }
            _ => None,
        }
    }
}
