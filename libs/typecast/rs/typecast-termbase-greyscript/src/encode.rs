use std::collections::BTreeSet;

use typecast_termbase_layout::{FieldPlan, TypeContent, TypePlan, VariantPlan};
use typedef_schema::TypeShape;

use crate::code::GreyScriptCode;
use crate::codec::{GreyScriptCodec, UnsupportedItem};

enum NumberRun {
    ScalarExpressions(Vec<String>),
    ScalarJoin(String),
    StructJoins(String),
    StringLengths(String),
}

impl<'a> GreyScriptCodec<'a> {
    pub(crate) fn write_encoders(
        &self,
        code: &mut GreyScriptCode,
        plan: &'a TypePlan<'a>,
        duplicate_variants: &BTreeSet<String>,
    ) -> Result<(), UnsupportedItem> {
        let TypeContent::Union(variants) = &plan.content else {
            unreachable!("find_union returns unions");
        };
        let name = plan.name();
        let mut variant_names = Vec::new();

        code.write_comment(plan.declaration.docs.lines());
        code.write_block(&format!("enum {name}"), "end enum", |code| {
            for variant in self.select_variants(variants) {
                code.write_line(&format!("{} = {}", variant.variant.name, variant.index));
            }
        });
        code.write_line("// @ignore self-assignment");
        code.write_line(&format!("export {name} = {name}"));

        for variant in self.select_variants(variants) {
            variant_names.push(format!(
                "{}: \"{}\"",
                variant.index,
                Self::to_snake(&variant.variant.name)?
            ));
        }

        code.write_line(&format!(
            "export {}_NAMES = {{{}}}",
            Self::to_constant(name),
            variant_names.join(", ")
        ));

        for variant in self.select_variants(variants) {
            let prefix = if duplicate_variants.contains(&variant.variant.name) {
                format!("{}_", Self::to_snake(name)?)
            } else {
                String::new()
            };

            self.write_encoder(code, variant, &prefix)?;
        }

        Ok(())
    }

    fn write_encoder(
        &self,
        code: &mut GreyScriptCode,
        variant: &VariantPlan<'a>,
        prefix: &str,
    ) -> Result<(), UnsupportedItem> {
        let name = format!("{prefix}{}", Self::to_snake(&variant.variant.name)?);
        let mut parameters = Vec::new();
        let mut runs = vec![NumberRun::ScalarExpressions(vec![
            variant.index.to_string(),
        ])];
        let mut text_parts = Vec::new();
        let mut prefix_statements = Vec::new();

        for field in self.select_fields(&variant.fields) {
            let field_name = Self::to_snake(&field.field.name)?;

            self.collect_parameters(field, &field_name, &mut parameters)?;
            self.collect_field(
                field,
                &field_name,
                &mut runs,
                &mut text_parts,
                &mut prefix_statements,
            )?;
        }

        code.write_line("");
        code.write_comment(variant.variant.docs.lines());
        code.write_block(
            &format!(
                "export encode_{name} = function({}): TermbaseValue",
                parameters.join(", ")
            ),
            "end function",
            |code| {
                for statement in &prefix_statements {
                    code.write_line(statement);
                }

                let text_parts = if text_parts.is_empty() {
                    "\"\"".to_owned()
                } else {
                    text_parts.join(" + ")
                };

                match Self::create_number_expression(code, &runs) {
                    Some(number_expression) => {
                        code.write_line(&format!("return [{number_expression}, {text_parts}]"));
                    }
                    None => {
                        code.write_line(&format!("return [_numbers.join(\",\"), {text_parts}]"));
                    }
                }
            },
        );

        Ok(())
    }

    fn collect_field(
        &self,
        field: &FieldPlan<'a>,
        name: &str,
        runs: &mut Vec<NumberRun>,
        text_parts: &mut Vec<String>,
        prefix_statements: &mut Vec<String>,
    ) -> Result<(), UnsupportedItem> {
        if field.is_unit_list {
            let units = format!("_{name}");

            prefix_statements.push(format!("{units} = _units({name})"));
            Self::push_scalar(runs, format!("{units}.len"));
            text_parts.push(units);

            return Ok(());
        }

        match &field.ty {
            TypeShape::String(_) => {
                prefix_statements.push(format!(
                    "if {name}.is_match(_ESCAPE_PATTERN) then {name} = _escape({name})"
                ));
                Self::push_scalar(runs, format!("{name}.len"));
                text_parts.push(name.to_owned());
            }
            TypeShape::List(item, _) => {
                Self::push_scalar(runs, format!("{name}.len"));

                match &**item {
                    TypeShape::Bool | TypeShape::Number(..) | TypeShape::Enumeration(_) => {
                        runs.push(NumberRun::ScalarJoin(name.to_owned()));
                    }
                    TypeShape::Struct(struct_name) if self.has_scalar_fields(struct_name) => {
                        runs.push(NumberRun::StructJoins(name.to_owned()));
                    }
                    TypeShape::String(_) => {
                        let text_elements = format!("_{name}");

                        prefix_statements.push(format!("{text_elements} = _escape_list({name})"));
                        runs.push(NumberRun::StringLengths(text_elements.clone()));
                        text_parts.push(format!("{text_elements}.join(\"\")"));
                    }
                    shape => {
                        return Err(UnsupportedItem(format!(
                            "encoding `{name}`, a list of {shape:?}"
                        )));
                    }
                }
            }
            shape => {
                for expression in self.create_scalar_expressions(shape, name)? {
                    Self::push_scalar(runs, expression);
                }
            }
        }

        Ok(())
    }

    fn create_number_expression(code: &mut GreyScriptCode, runs: &[NumberRun]) -> Option<String> {
        if !runs
            .iter()
            .any(|run| matches!(run, NumberRun::StructJoins(_) | NumberRun::StringLengths(_)))
        {
            let number_sources: Vec<String> = runs
                .iter()
                .map(|run| match run {
                    NumberRun::ScalarExpressions(expressions) => {
                        format!("[{}]", expressions.join(", "))
                    }
                    NumberRun::ScalarJoin(source)
                    | NumberRun::StructJoins(source)
                    | NumberRun::StringLengths(source) => source.clone(),
                })
                .collect();

            return Some(match &number_sources[..] {
                [source] => format!("{source}.join(\",\")"),
                number_sources => format!("({}).join(\",\")", number_sources.join(" + ")),
            });
        }

        for (position, run) in runs.iter().enumerate() {
            match run {
                NumberRun::ScalarExpressions(expressions) if position == 0 => {
                    code.write_line(&format!("_numbers = [{}]", expressions.join(", ")));
                }
                NumberRun::ScalarExpressions(expressions) => {
                    code.write_line(&format!(
                        "_numbers = _numbers + [{}]",
                        expressions.join(", ")
                    ));
                }
                NumberRun::ScalarJoin(source) => {
                    code.write_line(&format!(
                        "if {source}.len > 0 then _numbers.push({source}.join(\",\"))"
                    ));
                }
                NumberRun::StructJoins(source) => {
                    code.write_block(&format!("for _entry in {source}"), "end for", |code| {
                        code.write_line("_numbers.push(_entry.join(\",\"))");
                    });
                }
                NumberRun::StringLengths(source) => {
                    code.write_block(&format!("for _entry in {source}"), "end for", |code| {
                        code.write_line("_numbers.push(_entry.len)");
                    });
                }
            }
        }

        None
    }

    fn push_scalar(runs: &mut Vec<NumberRun>, expression: String) {
        match runs.last_mut() {
            Some(NumberRun::ScalarExpressions(expressions)) => expressions.push(expression),
            _ => runs.push(NumberRun::ScalarExpressions(vec![expression])),
        }
    }

    fn create_scalar_expressions(
        &self,
        shape: &TypeShape<'a>,
        name: &str,
    ) -> Result<Vec<String>, UnsupportedItem> {
        match shape {
            TypeShape::Bool | TypeShape::Number(..) | TypeShape::Enumeration(_) => {
                Ok(vec![name.to_owned()])
            }
            TypeShape::Struct(struct_name) => {
                let mut expressions = Vec::new();

                for field in self.select_fields(self.find_struct_fields(struct_name)) {
                    expressions.extend(self.create_scalar_expressions(
                        &field.ty,
                        &format!("{name}_{}", Self::to_snake(&field.field.name)?),
                    )?);
                }

                Ok(expressions)
            }
            shape => Err(UnsupportedItem(format!(
                "encoding `{name}` of the shape {shape:?} inside a struct"
            ))),
        }
    }

    fn has_scalar_fields(&self, name: &str) -> bool {
        self.select_fields(self.find_struct_fields(name))
            .all(|field| match &field.ty {
                TypeShape::Bool | TypeShape::Number(..) => !field.is_unit_list,
                TypeShape::Struct(name) => self.has_scalar_fields(name),
                _ => false,
            })
    }

    fn collect_parameters(
        &self,
        field: &FieldPlan<'a>,
        name: &str,
        parameters: &mut Vec<String>,
    ) -> Result<(), UnsupportedItem> {
        if let TypeShape::Struct(struct_name) = &field.ty {
            for field in self.select_fields(self.find_struct_fields(struct_name)) {
                self.collect_parameters(
                    field,
                    &format!("{name}_{}", Self::to_snake(&field.field.name)?),
                    parameters,
                )?;
            }

            return Ok(());
        }

        let ty = if field.is_unit_list {
            "list<number>|string".to_owned()
        } else {
            self.write_parameter_type(&field.ty)?
        };

        parameters.push(format!("{name}: {ty}"));

        Ok(())
    }

    fn write_parameter_type(&self, shape: &TypeShape<'a>) -> Result<String, UnsupportedItem> {
        match shape {
            TypeShape::Bool | TypeShape::Number(..) => Ok("number".to_owned()),
            TypeShape::String(_) => Ok("string".to_owned()),
            TypeShape::Enumeration(name) => Ok((*name).to_owned()),
            TypeShape::List(item, _) => Ok(format!("list<{}>", self.write_entry_type(item)?)),
            shape => Err(UnsupportedItem(format!(
                "a parameter of the shape {shape:?}"
            ))),
        }
    }

    fn write_entry_type(&self, shape: &TypeShape<'a>) -> Result<String, UnsupportedItem> {
        match shape {
            TypeShape::Bool | TypeShape::Number(..) => Ok("number".to_owned()),
            TypeShape::String(_) => Ok("string".to_owned()),
            TypeShape::Enumeration(name) => Ok((*name).to_owned()),
            TypeShape::Struct(name) => {
                let fields = self
                    .select_fields(self.find_struct_fields(name))
                    .map(|field| self.write_entry_type(&field.ty))
                    .collect::<Result<Vec<_>, _>>()?;

                Ok(format!("[{}]", fields.join(", ")))
            }
            shape => Err(UnsupportedItem(format!(
                "a list item of the shape {shape:?}"
            ))),
        }
    }
}
