mod patterns;

use patterns::PatternTableEncoder;
use typedef_cs::{CsCode, CsFloat, CsNumber};
use typedef_schema::{
    Length, NumberKind, PatternTable, RequirementTable, Schema, StringRequirements, TypeShape,
    Value,
};

const PATTERNS: &str = "Patterns";

/// The `Patterns` class is shared by every codec's generated code.
pub struct CsRequirementBuilder<'t> {
    requirements: &'t RequirementTable<'t>,
}

impl<'t> CsRequirementBuilder<'t> {
    pub fn new(requirements: &'t RequirementTable<'t>) -> Self {
        Self { requirements }
    }

    pub fn requires(&self, shape: &TypeShape<'_>) -> bool {
        self.requirements.requires(shape)
    }

    pub fn generate_patterns(&self, code: &mut CsCode) {
        let patterns = self.requirements.patterns();

        if patterns.is_empty() {
            return;
        }

        code.write_block(format!("file static class {PATTERNS}"), |code| {
            for (index, source) in patterns.iter().enumerate() {
                let table =
                    PatternTable::compile(source).expect("the constraints compile patterns");

                code.write_line(format!(
                    "public static readonly global::Typeport.Typedef.Core.Validation.Pattern Pattern{index} = global::Typeport.Typedef.Core.Validation.Pattern.Decode(\"{}\");",
                    PatternTableEncoder::new(&table).to_base64()
                ));
            }
        });
    }

    pub fn format_pattern_reference(&self, source: &str) -> String {
        let index = self
            .requirements
            .find_pattern_index(source)
            .expect("the requirements list every pattern");

        format!("{PATTERNS}.Pattern{index}")
    }

    pub fn create_string_arguments(&self, requirements: &StringRequirements) -> String {
        let pattern = requirements.pattern.as_deref().map_or_else(
            || "null".to_owned(),
            |pattern| self.format_pattern_reference(pattern),
        );

        format!(
            "{}, {pattern}",
            Self::create_length_arguments(requirements.length)
        )
    }

    pub fn create_length_arguments(length: Length) -> String {
        let max = length
            .max
            .map_or_else(|| "long.MaxValue".to_owned(), |max| format!("{max}L"));

        format!("{}L, {max}", length.min)
    }

    pub fn resolve_bounds(kind: NumberKind, shape: &TypeShape<'_>) -> Option<(String, String)> {
        let TypeShape::Number(_, bounds) = shape else {
            return None;
        };

        if bounds.is_any() {
            return None;
        }

        let (min, max) =
            Schema::resolve_bounds(kind, bounds).expect("the constraints verify bounds");
        let csharp = kind.to_cs_type();
        let bound = |value: Option<Value>, end: &str| match (value, Self::map_range_type(kind)) {
            (Some(Value::Integer(value)), "ulong") => format!("{value}ul"),
            (Some(Value::Integer(value)), "long") => format!("{value}L"),
            (Some(Value::Integer(value)), _) => format!("{value}d"),
            (Some(Value::Float(value)), _) => value.to_cs_literal(),
            (_, "double") => format!(
                "double.{}Infinity",
                if end == "Min" { "Negative" } else { "Positive" }
            ),
            (_, range) => format!("({range}){csharp}.{end}Value"),
        };

        Some((bound(min, "Min"), bound(max, "Max")))
    }

    pub fn map_range_type(kind: NumberKind) -> &'static str {
        match kind {
            NumberKind::U64 | NumberKind::Fixed64 => "ulong",
            NumberKind::F32 | NumberKind::F64 => "double",
            _ => "long",
        }
    }
}
