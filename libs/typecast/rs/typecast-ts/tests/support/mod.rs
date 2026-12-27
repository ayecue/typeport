use oxc_ast::ast::Expression;
use typedef_ts::Ts;

pub struct TsRender;

impl TsRender {
    pub fn expression<'a>(ts: &Ts<'a>, expression: Expression<'a>) -> String {
        let statement = ts.create_const("value", None, expression);
        let text = ts.print(vec![statement]);

        text.trim()
            .strip_prefix("const value = ")
            .and_then(|suffix| suffix.strip_suffix(';'))
            .unwrap_or_else(|| panic!("an initializer in {text:?}"))
            .to_owned()
    }

    pub fn expressions<'a>(ts: &Ts<'a>, expressions: Vec<Expression<'a>>) -> Vec<String> {
        expressions
            .into_iter()
            .map(|expression| Self::expression(ts, expression))
            .collect()
    }
}

pub struct PatternSource;

impl PatternSource {
    pub fn extract_from_decode_calls(text: &str) -> Vec<String> {
        text.lines()
            .filter_map(|line| {
                let (_, suffix) = line.split_once(".decode(\"")?;
                let (payload, _) = suffix.split_once("\")").expect("a closing call");

                Some(payload.to_owned())
            })
            .collect()
    }
}
