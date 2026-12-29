use oxc_ast::ast::{Expression, Statement};
use typedef_schema::{
    Length, PatternTable, RequirementTable, Schema, StringRequirements, TypeShape, Value,
};
use typedef_ts::{PATTERN_SYMBOL, Ts};

const INFINITY: &str = "Infinity";
const PATTERN: &str = "PATTERN_";
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Pattern constants are shared by every codec's generated code.
pub struct TsRequirementBuilder<'t, 'a> {
    ts: &'t Ts<'a>,
    requirements: &'t RequirementTable<'t>,
    patterns: Vec<String>,
}

impl<'t, 'a> TsRequirementBuilder<'t, 'a> {
    pub fn new(ts: &'t Ts<'a>, requirements: &'t RequirementTable<'t>) -> Self {
        let patterns = (0..requirements.patterns().len())
            .map(|index| ts.allocate_name(&format!("{PATTERN}{index}")))
            .collect();

        Self {
            ts,
            requirements,
            patterns,
        }
    }

    pub fn requires(&self, shape: &TypeShape<'_>) -> bool {
        self.requirements.requires(shape)
    }

    pub fn create_length_arguments(&self, length: Length) -> Vec<Expression<'a>> {
        let ts = self.ts;

        vec![
            ts.create_number_literal(length.min),
            length.max.map_or_else(
                || ts.create_global(INFINITY),
                |max| ts.create_number_literal(max),
            ),
        ]
    }

    pub fn create_string_arguments(
        &self,
        requirements: &StringRequirements,
    ) -> Vec<Expression<'a>> {
        let ts = self.ts;
        let mut arguments = self.create_length_arguments(requirements.length);

        if let Some(pattern) = &requirements.pattern {
            arguments.push(ts.create_id(&self.find_pattern_name(pattern)));
        }

        arguments
    }

    pub fn create_bound_arguments(&self, shape: &TypeShape<'_>) -> Option<Vec<Expression<'a>>> {
        let ts = self.ts;
        let TypeShape::Number(kind, bounds) = shape else {
            return None;
        };

        if bounds.is_any() {
            return None;
        }

        let (min, max) =
            Schema::resolve_bounds(*kind, bounds).expect("the constraints verify bounds");
        #[expect(
            clippy::cast_precision_loss,
            reason = "64-bit integers are bigints; other integers are exact JS numbers"
        )]
        let create_bound = |value: Option<Value>, infinity: f64| match value {
            Some(Value::Integer(value)) if kind.is_64_bit_integer() => {
                ts.create_bigint_literal(value)
            }
            Some(Value::Integer(value)) => ts.create_number_literal(value as f64),
            Some(Value::Float(value)) => ts.create_number_literal(value),
            _ => ts.create_number_literal(infinity),
        };

        Some(vec![
            create_bound(min, f64::NEG_INFINITY),
            create_bound(max, f64::INFINITY),
        ])
    }

    pub fn find_pattern_name(&self, source: &str) -> String {
        let index = self
            .requirements
            .find_pattern_index(source)
            .expect("the requirements list every pattern");

        self.patterns[index].clone()
    }

    pub fn generate_patterns(&self) -> Vec<Statement<'a>> {
        let ts = self.ts;

        self.requirements
            .patterns()
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let table =
                    PatternTable::compile(source).expect("the constraints compile patterns");

                ts.create_const(
                    &self.patterns[index],
                    None,
                    ts.create_method_call(
                        ts.create_id(ts.import_runtime(PATTERN_SYMBOL)),
                        "decode",
                        vec![ts.create_string_literal(&Self::encode_base64(
                            &Self::encode_table_bytes(&table),
                        ))],
                    ),
                )
            })
            .collect()
    }

    fn encode_table_bytes(table: &PatternTable) -> Vec<u8> {
        let mut bytes = Vec::new();

        bytes.extend_from_slice(&table.start.to_le_bytes());
        for length in [table.base.len(), table.next.len()] {
            let length = u32::try_from(length).expect("a pattern's table fits 32 bits");

            bytes.extend_from_slice(&length.to_le_bytes());
        }

        bytes.extend_from_slice(&table.classes);
        table
            .base
            .iter()
            .for_each(|base| bytes.extend_from_slice(&base.to_le_bytes()));
        table
            .next
            .iter()
            .for_each(|next| bytes.extend_from_slice(&next.to_le_bytes()));
        table
            .owner
            .iter()
            .for_each(|owner| bytes.extend_from_slice(&owner.to_le_bytes()));
        bytes.extend(table.acceptance.iter().map(|&accepts| u8::from(accepts)));

        bytes
    }

    fn encode_base64(bytes: &[u8]) -> String {
        let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);

        for chunk in bytes.chunks(3) {
            let word = chunk
                .iter()
                .enumerate()
                .fold(0_u32, |word, (index, &byte)| {
                    word | u32::from(byte) << (16 - 8 * index)
                });

            for index in 0..4 {
                if index <= chunk.len() {
                    text.push(BASE64[(word >> (18 - 6 * index) & 0x3f) as usize] as char);
                } else {
                    text.push('=');
                }
            }
        }

        text
    }
}
