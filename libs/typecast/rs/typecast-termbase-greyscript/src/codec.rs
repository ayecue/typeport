use std::collections::BTreeSet;
use std::fmt;

use typecast_termbase_layout::{
    FieldPlan, FieldsPlan, MemberPlan, TermbaseLayout, TypeContent, TypePlan, VariantPlan,
};
use typedef_schema::{Name, TypeShape};

use crate::code::GreyScriptCode;

/// The codec of one minor, `MINOR` in the generated code: it encodes and decodes the fields, members and variants of
/// that minor and decodes only lines of that minor, at which Greybel's terminals respond to a program. Generated functions
/// never read `self`, so callers may bind them.
pub struct GreyScriptCodec<'a> {
    pub(crate) layout: &'a TermbaseLayout<'a>,
    minor: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedItem(pub String);

impl fmt::Display for UnsupportedItem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the GreyScript codec doesn't support {}", self.0)
    }
}

impl std::error::Error for UnsupportedItem {}

impl<'a> GreyScriptCodec<'a> {
    pub(crate) const ESCAPE: char = '~';
    const HELPERS: &[&str] = &[
        "units",
        "escape",
        "escape_list",
        "unescape",
        "ESCAPE_PATTERN",
    ];
    pub(crate) const MODULE: &str = "termbase";
    const RESERVED_NAMES: &[&str] = &[
        "and", "break", "continue", "else", "end", "false", "for", "function", "globals", "if",
        "in", "isa", "locals", "new", "not", "null", "or", "outer", "params", "return", "self",
        "super", "then", "true", "while",
    ];
    pub const RUNTIME: &str = include_str!("runtime.src");

    #[must_use]
    pub const fn new(layout: &'a TermbaseLayout<'a>, minor: u16) -> Self {
        Self { layout, minor }
    }

    pub fn generate(
        &self,
        encoder_unions: &[&str],
        decoder_unions: &[&str],
    ) -> Result<String, UnsupportedItem> {
        let mut code = GreyScriptCode::default();
        let mut decoder_declarations = BTreeSet::new();

        for name in decoder_unions {
            self.collect_declarations(
                &TypeShape::Union(self.find_union(name)?.name()),
                &mut decoder_declarations,
            );
        }

        code.write_line(&format!(
            "const {{ {} }} = {}",
            Self::HELPERS
                .iter()
                .map(|helper| format!("{helper} as _{helper}"))
                .collect::<Vec<_>>()
                .join(", "),
            Self::MODULE
        ));
        code.write_line(&format!("export MINOR = {}", self.minor));

        if !encoder_unions.is_empty() {
            code.write_line("");
            code.write_line("// The numbers and the strings of a termbase value.");
            code.write_line("type TermbaseValue = [string, string]");
        }

        self.write_enumerations(&mut code, &decoder_declarations);

        let duplicate_variants = self.find_duplicate_variants(encoder_unions)?;

        for name in encoder_unions {
            code.write_line("");
            self.write_encoders(&mut code, self.find_union(name)?, &duplicate_variants)?;
        }

        for name in decoder_unions {
            code.write_line("");
            self.write_decoder(&mut code, self.find_union(name)?, &decoder_declarations)?;
        }

        Ok(code.into_text())
    }

    fn find_duplicate_variants(
        &self,
        unions: &[&str],
    ) -> Result<BTreeSet<String>, UnsupportedItem> {
        let mut names = BTreeSet::new();
        let mut duplicates = BTreeSet::new();

        for name in unions {
            let TypeContent::Union(variants) = &self.find_union(name)?.content else {
                unreachable!("find_union returns unions");
            };

            for variant in self.select_variants(variants) {
                if !names.insert(variant.variant.name.clone()) {
                    duplicates.insert(variant.variant.name.clone());
                }
            }
        }

        Ok(duplicates)
    }

    pub(crate) fn find_union(&self, name: &str) -> Result<&'a TypePlan<'a>, UnsupportedItem> {
        self.layout
            .find_type(name)
            .filter(|plan| matches!(plan.content, TypeContent::Union(_)))
            .ok_or_else(|| UnsupportedItem(format!("`{name}`, which isn't a union of the schema")))
    }

    pub(crate) fn find_struct_fields(&self, name: &str) -> &'a FieldsPlan<'a> {
        self.layout.find_struct_fields(name)
    }

    /// The fields of the codec's minor: those a later minor adds are neither written nor read.
    pub(crate) fn select_fields<'p>(
        &self,
        fields: &'p FieldsPlan<'a>,
    ) -> impl Iterator<Item = &'p FieldPlan<'a>> + use<'p, 'a> {
        let minor = self.minor;

        fields.fields().filter(move |field| field.since <= minor)
    }

    pub(crate) fn select_variants<'p>(
        &self,
        variants: &'p [VariantPlan<'a>],
    ) -> impl Iterator<Item = &'p VariantPlan<'a>> + use<'p, 'a> {
        let minor = self.minor;

        variants
            .iter()
            .filter(move |variant| variant.since <= minor)
    }

    fn select_members<'p>(
        &self,
        members: &'p [MemberPlan<'a>],
    ) -> impl Iterator<Item = &'p MemberPlan<'a>> + use<'p, 'a> {
        let minor = self.minor;

        members.iter().filter(move |member| member.since <= minor)
    }

    pub(crate) fn to_snake(name: &str) -> Result<String, UnsupportedItem> {
        let snake = if name.chars().next().is_some_and(char::is_uppercase) {
            Name::from_pascal(name).to_snake()
        } else {
            name.to_owned()
        };

        if Self::RESERVED_NAMES.contains(&snake.as_str()) {
            return Err(UnsupportedItem(format!(
                "the name `{snake}`, which GreyScript reserves"
            )));
        }

        Ok(snake)
    }

    pub(crate) fn to_constant(name: &str) -> String {
        Name::from_pascal(name).to_snake().to_ascii_uppercase()
    }

    fn collect_declarations(&self, shape: &TypeShape<'a>, names: &mut BTreeSet<String>) {
        match shape {
            TypeShape::List(item, _) | TypeShape::Nullable(item) => {
                self.collect_declarations(item, names);
            }
            TypeShape::Enumeration(name) => {
                names.insert((*name).to_owned());
            }
            TypeShape::Struct(name) => {
                if names.insert((*name).to_owned()) {
                    for field in self.select_fields(self.find_struct_fields(name)) {
                        self.collect_declarations(&field.ty, names);
                    }
                }
            }
            TypeShape::Union(name) => {
                let Some(TypeContent::Union(variants)) =
                    self.layout.find_type(name).map(|plan| &plan.content)
                else {
                    return;
                };

                for field in self
                    .select_variants(variants)
                    .flat_map(|variant| self.select_fields(&variant.fields))
                {
                    self.collect_declarations(&field.ty, names);
                }
            }
            _ => {}
        }
    }

    /// Exports every enumeration so programs can use members absent from decoded fields.
    fn write_enumerations(
        &self,
        code: &mut GreyScriptCode,
        decoder_declarations: &BTreeSet<String>,
    ) {
        for plan in self.layout.types() {
            let TypeContent::Enumeration(members) = &plan.content else {
                continue;
            };
            let name = plan.name();

            code.write_line("");
            code.write_comment(plan.declaration.docs.lines());
            code.write_block(&format!("enum {name}"), "end enum", |code| {
                for member in self.select_members(members) {
                    code.write_comment(member.member.docs.lines());
                    code.write_line(&format!("{} = {}", member.member.name, member.value));
                }
            });
            code.write_line("// @ignore self-assignment");
            code.write_line(&format!("export {name} = {name}"));

            if decoder_declarations.contains(name) {
                let names: Vec<String> = self
                    .select_members(members)
                    .map(|member| format!("{}: \"{}\"", member.value, member.member.name))
                    .collect();

                code.write_line(&format!(
                    "{}_NAMES = {{{}}}",
                    Self::to_constant(name),
                    names.join(", ")
                ));
            }
        }
    }
}
