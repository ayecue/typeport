use std::collections::BTreeSet;

use typecast_termbase_layout::{FieldPlan, TypeContent, TypePlan, VariantPlan};
use typedef_schema::TypeShape;

use crate::code::GreyScriptCode;
use crate::codec::{GreyScriptCodec, UnsupportedItem};

enum ValueRun {
    Values(Vec<String>),
    Items(String),
    Entries(String),
    Lengths(String),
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
        let mut names = Vec::new();

        code.write_comment(plan.declaration.docs.lines());
        code.write_block(&format!("enum {name}"), "end enum", |code| {
            for variant in self.select_variants(variants) {
                code.write_line(&format!("{} = {}", variant.variant.name, variant.index));
            }
        });
        code.write_line("// @ignore self-assignment");
        code.write_line(&format!("export {name} = {name}"));

        for variant in self.select_variants(variants) {
            names.push(format!(
                "{}: \"{}\"",
                variant.index,
                Self::to_snake(&variant.variant.name)?
            ));
        }

        code.write_line(&format!(
            "export {}_NAMES = {{{}}}",
            Self::to_constant(name),
            names.join(", ")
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
        let mut parts = vec![ValueRun::Values(vec![variant.index.to_string()])];
        let mut buffer = Vec::new();
        let mut statements = Vec::new();

        for field in self.select_fields(&variant.fields) {
            let field_name = Self::to_snake(&field.field.name)?;

            self.collect_parameters(field, &field_name, &mut parameters)?;
            self.collect_field(field, &field_name, &mut parts, &mut buffer, &mut statements)?;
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
                for statement in &statements {
                    code.write_line(statement);
                }

                let buffer = if buffer.is_empty() {
                    "\"\"".to_owned()
                } else {
                    buffer.join(" + ")
                };

                match Self::create_number_expression(code, &parts) {
                    Some(values) => code.write_line(&format!("return [{values}, {buffer}]")),
                    None => code.write_line(&format!("return [_values.join(\",\"), {buffer}]")),
                }
            },
        );

        Ok(())
    }

    fn collect_field(
        &self,
        field: &FieldPlan<'a>,
        name: &str,
        parts: &mut Vec<ValueRun>,
        buffer: &mut Vec<String>,
        statements: &mut Vec<String>,
    ) -> Result<(), UnsupportedItem> {
        if field.is_unit_list {
            let units = format!("_{name}");

            statements.push(format!("{units} = _units({name})"));
            Self::push_value(parts, format!("{units}.len"));
            buffer.push(units);

            return Ok(());
        }

        match &field.ty {
            TypeShape::String(_) => {
                statements.push(format!(
                    "if {name}.is_match(_ESCAPE_PATTERN) then {name} = _escape({name})"
                ));
                Self::push_value(parts, format!("{name}.len"));
                buffer.push(name.to_owned());
            }
            TypeShape::List(item, _) => {
                Self::push_value(parts, format!("{name}.len"));

                match &**item {
                    TypeShape::Bool | TypeShape::Number(..) | TypeShape::Enumeration(_) => {
                        parts.push(ValueRun::Items(name.to_owned()));
                    }
                    TypeShape::Struct(struct_name) if self.has_scalar_fields(struct_name) => {
                        parts.push(ValueRun::Entries(name.to_owned()));
                    }
                    TypeShape::String(_) => {
                        let texts = format!("_{name}");

                        statements.push(format!("{texts} = _escape_list({name})"));
                        parts.push(ValueRun::Lengths(texts.clone()));
                        buffer.push(format!("{texts}.join(\"\")"));
                    }
                    shape => {
                        return Err(UnsupportedItem(format!(
                            "encoding `{name}`, a list of {shape:?}"
                        )));
                    }
                }
            }
            shape => {
                for value in self.create_values(shape, name)? {
                    Self::push_value(parts, value);
                }
            }
        }

        Ok(())
    }

    fn create_number_expression(code: &mut GreyScriptCode, parts: &[ValueRun]) -> Option<String> {
        if !parts
            .iter()
            .any(|part| matches!(part, ValueRun::Entries(_) | ValueRun::Lengths(_)))
        {
            let lists: Vec<String> = parts
                .iter()
                .map(|part| match part {
                    ValueRun::Values(values) => format!("[{}]", values.join(", ")),
                    ValueRun::Items(name) | ValueRun::Entries(name) | ValueRun::Lengths(name) => {
                        name.clone()
                    }
                })
                .collect();

            return Some(match &lists[..] {
                [list] => format!("{list}.join(\",\")"),
                lists => format!("({}).join(\",\")", lists.join(" + ")),
            });
        }

        for (position, part) in parts.iter().enumerate() {
            match part {
                ValueRun::Values(values) if position == 0 => {
                    code.write_line(&format!("_values = [{}]", values.join(", ")));
                }
                ValueRun::Values(values) => {
                    code.write_line(&format!("_values = _values + [{}]", values.join(", ")));
                }
                ValueRun::Items(name) => {
                    code.write_line(&format!(
                        "if {name}.len > 0 then _values.push({name}.join(\",\"))"
                    ));
                }
                ValueRun::Entries(name) => {
                    code.write_block(&format!("for _entry in {name}"), "end for", |code| {
                        code.write_line("_values.push(_entry.join(\",\"))");
                    });
                }
                ValueRun::Lengths(name) => {
                    code.write_block(&format!("for _entry in {name}"), "end for", |code| {
                        code.write_line("_values.push(_entry.len)");
                    });
                }
            }
        }

        None
    }

    fn push_value(parts: &mut Vec<ValueRun>, value: String) {
        match parts.last_mut() {
            Some(ValueRun::Values(values)) => values.push(value),
            _ => parts.push(ValueRun::Values(vec![value])),
        }
    }

    fn create_values(
        &self,
        shape: &TypeShape<'a>,
        name: &str,
    ) -> Result<Vec<String>, UnsupportedItem> {
        match shape {
            TypeShape::Bool | TypeShape::Number(..) | TypeShape::Enumeration(_) => {
                Ok(vec![name.to_owned()])
            }
            TypeShape::Struct(struct_name) => {
                let mut values = Vec::new();

                for field in self.select_fields(self.find_struct_fields(struct_name)) {
                    values.extend(self.create_values(
                        &field.ty,
                        &format!("{name}_{}", Self::to_snake(&field.field.name)?),
                    )?);
                }

                Ok(values)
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
