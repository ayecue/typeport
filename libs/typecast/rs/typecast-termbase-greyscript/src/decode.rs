use std::collections::BTreeSet;

use typecast_termbase_layout::{FieldsPlan, TypeContent, TypePlan};
use typedef_schema::TypeShape;

use crate::code::GreyScriptCode;
use crate::codec::{GreyScriptCodec, UnsupportedItem};

enum Target<'t> {
    Key { owner: &'t str, key: &'t str },
    Push(&'t str),
}

impl Target<'_> {
    fn assign(&self, expression: &str) -> String {
        match self {
            Self::Key { owner, key } => format!("{owner}.{key} = {expression}"),
            Self::Push(destination) => format!("{destination}.push({expression})"),
        }
    }
}

impl<'a> GreyScriptCodec<'a> {
    pub(crate) fn write_decoder(
        &self,
        code: &mut GreyScriptCode,
        plan: &'a TypePlan<'a>,
        decoder_declarations: &BTreeSet<String>,
    ) -> Result<(), UnsupportedItem> {
        let TypeContent::Union(variants) = &plan.content else {
            unreachable!("find_union returns unions");
        };
        let union_name = plan.name();
        let union_key = Self::to_snake(union_name)?;
        let decoder_table = format!("{}_DECODERS", Self::to_constant(union_name));
        let mut variant_types = Vec::new();
        let mut decoder_entries = Vec::new();

        for struct_plan in self.layout.types() {
            if let TypeContent::Struct(fields) = &struct_plan.content
                && decoder_declarations.contains(struct_plan.name())
            {
                code.write_comment(struct_plan.declaration.docs.lines());
                self.write_type(code, struct_plan.name(), None, fields)?;
                code.write_line("");
            }
        }

        for variant in self.select_variants(variants) {
            let variant_key = Self::to_snake(&variant.variant.name)?;
            let type_name = format!("{}{union_name}", variant.variant.name);

            code.write_comment(variant.variant.docs.lines());
            self.write_type(code, &type_name, Some(&variant_key), &variant.fields)?;
            code.write_line("");
            code.write_block(
                &format!(
                    "decode_{variant_key} = function(_numbers: list<string>, _text_buffer: string, _cursor: list<number>): {type_name}|null"
                ),
                "end function",
                |code| {
                    code.write_line(&format!("_value = {{\"kind\": \"{variant_key}\"}}"));
                    code.write_line("_i = _cursor[0]");
                    code.write_line("_position = _cursor[1]");
                    self.write_fields_read(code, &variant.fields, "_value", 0)?;
                    code.write_line("_cursor[0] = _i");
                    code.write_line("_cursor[1] = _position");
                    code.write_line("return _value");

                    Ok::<_, UnsupportedItem>(())
                },
            )?;
            code.write_line("");
            decoder_entries.push(format!("{}: @decode_{variant_key}", variant.index));
            variant_types.push(type_name);
        }

        code.write_comment(plan.declaration.docs.lines());

        if variant_types.is_empty() {
            code.write_line(&format!("type {union_name} = null"));
        } else {
            code.write_line(&format!("type {union_name} = {}", variant_types.join("|")));
        }

        code.write_line(&format!(
            "{decoder_table} = {{{}}}",
            decoder_entries.join(", ")
        ));
        code.write_line("");
        code.write_block(
            &format!(
                "read_{union_key} = function(_numbers: list<string>, _text_buffer: string, _cursor: list<number>): {union_name}|null"
            ),
            "end function",
            |code| {
                code.write_line("if _cursor[0] >= _numbers.len then return null");
                code.write_line("_variant = val(_numbers[_cursor[0]])");
                code.write_line(&format!("if not {decoder_table}.hasIndex(_variant) then return null"));
                code.write_line("_cursor[0] = _cursor[0] + 1");
                code.write_line(&format!("_decode = @{decoder_table}[_variant]"));
                code.write_line("return _decode(_numbers, _text_buffer, _cursor)");
            },
        );
        code.write_line("");
        code.write_block(
            &format!("export decode_{union_key} = function(text: string): list<{union_name}>|null"),
            "end function",
            |code| {
                Self::write_body_split(code);
                code.write_line(
                    "if _header.len != 3 or val(_header[0]) != MINOR or _header[1] != \"0\" then return null",
                );
                code.write_line("_count = val(_header[2])");
                code.write_block("if _count == 0 then", "end if", |code| {
                    code.write_line("if _text_buffer == \"\" and _numbers == [\"\"] then return []");
                    code.write_line("return null");
                });
                code.write_line("_cursor = [0, 0]");
                code.write_line("_batch = []");
                code.write_block("while _batch.len < _count", "end while", |code| {
                    code.write_line(&format!("_value = read_{union_key}(_numbers, _text_buffer, _cursor)"));
                    code.write_line("if _value == null then return null");
                    code.write_line("_batch.push(_value)");
                });
                code.write_line(
                    "if _cursor[0] != _numbers.len or _cursor[1] != _text_buffer.len then return null",
                );
                code.write_line("return _batch");
            },
        );

        Ok(())
    }

    fn write_body_split(code: &mut GreyScriptCode) {
        code.write_line("_end = text.indexOf(\"|\")");
        code.write_line("if _end == null then return null");
        code.write_line("_header = text[:_end].split(\",\")");
        code.write_line("_text_buffer = text[_end + 1:]");
        code.write_line("_end = _text_buffer.indexOf(\"|\")");
        code.write_line("if _end == null then return null");
        code.write_line("_numbers = _text_buffer[:_end].split(\",\")");
        code.write_line("_text_buffer = _text_buffer[_end + 1:]");
    }

    fn write_type(
        &self,
        code: &mut GreyScriptCode,
        name: &str,
        kind: Option<&str>,
        fields: &FieldsPlan<'a>,
    ) -> Result<(), UnsupportedItem> {
        code.write_block(&format!("type {name}"), "end type", |code| {
            if let Some(kind) = kind {
                code.write_line(&format!("kind: \"{kind}\""));
            }

            for field in self.select_fields(fields) {
                code.write_comment(field.field.docs.lines());
                code.write_line(&format!(
                    "{}: {}",
                    Self::to_snake(&field.field.name)?,
                    Self::write_value_type(&field.ty)?
                ));
            }

            Ok(())
        })
    }

    fn write_value_type(shape: &TypeShape<'a>) -> Result<String, UnsupportedItem> {
        match shape {
            TypeShape::Bool | TypeShape::Number(..) => Ok("number".to_owned()),
            TypeShape::String(_) => Ok("string".to_owned()),
            TypeShape::Enumeration(name) | TypeShape::Struct(name) => Ok((*name).to_owned()),
            TypeShape::List(item, _) => Ok(format!("list<{}>", Self::write_value_type(item)?)),
            TypeShape::Nullable(inner) => Ok(format!("{}|null", Self::write_value_type(inner)?)),
            shape => Err(UnsupportedItem(format!("decoding the shape {shape:?}"))),
        }
    }

    fn write_fields_read(
        &self,
        code: &mut GreyScriptCode,
        fields: &FieldsPlan<'a>,
        owner: &str,
        depth: usize,
    ) -> Result<(), UnsupportedItem> {
        if self.select_fields(fields).any(|field| field.is_unit_list) {
            return Err(UnsupportedItem("decoding unit lists".to_owned()));
        }

        let fields: Vec<_> = self.select_fields(fields).collect();
        let mut offset = 0;
        let mut has_count_check = false;

        for (position, field) in fields.iter().enumerate() {
            if !has_count_check {
                let count: usize = fields[position..]
                    .iter()
                    .map(|field| self.count_numbers(&field.ty))
                    .sum();

                code.write_line(&format!(
                    "if _i + {} > _numbers.len then return null",
                    offset + count
                ));
                has_count_check = true;
            }

            let key = Self::to_snake(&field.field.name)?;

            self.write_value_read(
                code,
                &field.ty,
                &Target::Key { owner, key: &key },
                depth,
                &mut offset,
            )?;

            if self.has_variable_width(&field.ty) {
                has_count_check = false;
            }
        }

        Self::write_offset(code, &mut offset);

        Ok(())
    }

    fn write_offset(code: &mut GreyScriptCode, offset: &mut usize) {
        if *offset > 0 {
            code.write_line(&format!("_i = _i + {offset}"));
            *offset = 0;
        }
    }

    fn count_numbers(&self, shape: &TypeShape<'a>) -> usize {
        match shape {
            TypeShape::Struct(name) => self
                .select_fields(self.find_struct_fields(name))
                .map(|field| self.count_numbers(&field.ty))
                .sum(),
            _ => 1,
        }
    }

    fn has_variable_width(&self, shape: &TypeShape<'a>) -> bool {
        match shape {
            TypeShape::List(..) | TypeShape::Nullable(_) => true,
            TypeShape::Struct(name) => self
                .select_fields(self.find_struct_fields(name))
                .any(|field| self.has_variable_width(&field.ty)),
            _ => false,
        }
    }

    fn write_value_read(
        &self,
        code: &mut GreyScriptCode,
        shape: &TypeShape<'a>,
        target: &Target<'_>,
        depth: usize,
        offset: &mut usize,
    ) -> Result<(), UnsupportedItem> {
        let number = if *offset == 0 {
            "_numbers[_i]".to_owned()
        } else {
            format!("_numbers[_i + {offset}]")
        };

        match shape {
            TypeShape::Bool => code.write_line(&target.assign(&format!("val({number}) == 1"))),
            TypeShape::Number(..) => code.write_line(&target.assign(&format!("val({number})"))),
            TypeShape::Enumeration(name) => {
                code.write_line(&format!("_member = val({number})"));
                code.write_line(&format!(
                    "if not {}_NAMES.hasIndex(_member) then return null",
                    Self::to_constant(name)
                ));
                code.write_line(&target.assign("_member"));
            }
            TypeShape::String(_) => {
                code.write_line(&format!("_length = val({number})"));
                code.write_line(
                    "if _length < 0 or _position + _length > _text_buffer.len then return null",
                );
                code.write_line("_text = _text_buffer[_position : _position + _length]");
                code.write_line(&format!(
                    "if _text.indexOf(\"{}\") != null then _text = _unescape(_text)",
                    Self::ESCAPE
                ));
                code.write_line(&target.assign("_text"));
                code.write_line("_position = _position + _length");
            }
            TypeShape::Struct(name) if self.has_variable_width(shape) => {
                let owner = format!("_value{depth}");

                Self::write_offset(code, offset);
                code.write_line(&format!("{owner} = {{}}"));
                self.write_fields_read(code, self.find_struct_fields(name), &owner, depth + 1)?;
                code.write_line(&target.assign(&owner));

                return Ok(());
            }
            TypeShape::Struct(name) => {
                let owner = format!("_value{depth}");

                code.write_line(&format!("{owner} = {{}}"));

                for field in self.select_fields(self.find_struct_fields(name)) {
                    let key = Self::to_snake(&field.field.name)?;

                    self.write_value_read(
                        code,
                        &field.ty,
                        &Target::Key {
                            owner: &owner,
                            key: &key,
                        },
                        depth + 1,
                        offset,
                    )?;
                }

                code.write_line(&target.assign(&owner));

                return Ok(());
            }
            TypeShape::List(item, _) => {
                let count = format!("_count{depth}");
                let elements = format!("_elements{depth}");

                code.write_line(&format!("{count} = val({number})"));
                *offset += 1;
                Self::write_offset(code, offset);

                if matches!(**item, TypeShape::Number(..)) {
                    code.write_line(&format!(
                        "if {count} < 0 or _i + {count} > _numbers.len then return null"
                    ));
                    code.write_line(&format!("{elements} = _numbers[_i : _i + {count}]"));
                    code.write_block(
                        &format!("for _index in {elements}.indexes"),
                        "end for",
                        |code| {
                            code.write_line(&format!(
                                "{elements}[_index] = val({elements}[_index])"
                            ));
                        },
                    );
                    code.write_line(&format!("_i = _i + {count}"));
                    code.write_line(&target.assign(&elements));

                    return Ok(());
                }

                let width = self.count_numbers(item);

                code.write_line(&format!(
                    "if {count} < 0 or _i + {count} * {width} > _numbers.len then return null"
                ));
                code.write_line(&format!("{elements} = []"));
                code.write_block(
                    &format!("while {elements}.len < {count}"),
                    "end while",
                    |code| {
                        if let TypeShape::Struct(name) = &**item
                            && self.has_variable_width(item)
                        {
                            let owner = format!("_value{}", depth + 1);

                            code.write_line(&format!("{owner} = {{}}"));
                            self.write_fields_read(
                                code,
                                self.find_struct_fields(name),
                                &owner,
                                depth + 2,
                            )?;
                            code.write_line(&format!("{elements}.push({owner})"));

                            return Ok(());
                        }

                        let mut item_offset = 0;

                        self.write_value_read(
                            code,
                            item,
                            &Target::Push(&elements),
                            depth + 1,
                            &mut item_offset,
                        )?;
                        Self::write_offset(code, &mut item_offset);

                        Ok::<_, UnsupportedItem>(())
                    },
                )?;
                code.write_line(&target.assign(&elements));

                return Ok(());
            }
            TypeShape::Nullable(inner) => {
                code.write_line(&format!("_present = val({number})"));
                *offset += 1;
                Self::write_offset(code, offset);
                code.write_block("if _present == 1 then", "else", |code| {
                    let mut inner_offset = 0;

                    if !matches!(**inner, TypeShape::Struct(_)) || !self.has_variable_width(inner) {
                        code.write_line(&format!(
                            "if _i + {} > _numbers.len then return null",
                            self.count_numbers(inner)
                        ));
                    }

                    self.write_value_read(code, inner, target, depth, &mut inner_offset)?;
                    Self::write_offset(code, &mut inner_offset);

                    Ok::<_, UnsupportedItem>(())
                })?;
                code.write_inner_lines(|code| {
                    code.write_line("if _present != 0 then return null");
                    code.write_line(&target.assign("null"));
                });
                code.write_line("end if");

                return Ok(());
            }
            shape => {
                return Err(UnsupportedItem(format!("decoding the shape {shape:?}")));
            }
        }

        *offset += 1;

        Ok(())
    }
}
