mod options;

use std::fmt::Write;

use typecast_termbase_greyscript::GreyScriptCodec;
use typecast_termbase_layout::TermbaseLayout;
use typedef_schema::TypeKind;
use typeport_generator_core::{
    DefinitionGenerator, GenerationError, ModuleName, OutputFile, ProtocolModule, SchemaModule,
    Support,
};

pub use crate::options::{GreyScriptOptions, RuntimeModule, VariantSet};

/// One module per schema with the termbase codec: its enumerations, the encoders and decoders of the unions the
/// options name, at the minor of the schema's version.
#[derive(Debug, Clone, Copy, Default)]
pub struct GreyScriptGenerator;

impl GreyScriptGenerator {
    const CODEC: &str = "termbase";

    fn reject(module: &SchemaModule<'_>, reason: impl std::fmt::Display) -> GenerationError {
        GenerationError::Definition(format!("{}: {reason}", module.source))
    }

    fn write_variant_set(
        module: &SchemaModule<'_>,
        variant_set: &VariantSet,
        text: &mut String,
    ) -> Result<(), GenerationError> {
        let Some(TypeKind::Union(variants)) = module
            .schema
            .find_declaration(&variant_set.union)
            .map(|declaration| &declaration.kind)
        else {
            return Err(Self::reject(
                module,
                format!(
                    "the variant set `{}` names `{}`, which isn't a union of the schema",
                    variant_set.name, variant_set.union
                ),
            ));
        };
        let indexes: Vec<String> = variants
            .iter()
            .filter(|variant| variant.tags.has(&variant_set.tag))
            .map(|variant| format!("{}: 1", variant.index))
            .collect();

        text.push('\n');

        if !variant_set.comment.is_empty() {
            let _ = writeln!(text, "// {}", variant_set.comment);
        }

        let _ = writeln!(
            text,
            "export {} = {{{}}}",
            variant_set.name,
            indexes.join(", ")
        );

        Ok(())
    }
}

impl DefinitionGenerator for GreyScriptGenerator {
    type Options = GreyScriptOptions;

    fn name(&self) -> &'static str {
        "greyscript"
    }

    fn describe_support(&self) -> Support {
        Support {
            codecs: vec![Self::CODEC],
            roles: Vec::new(),
            migrations: false,
        }
    }

    fn name_file(&self, module: &ModuleName, options: &GreyScriptOptions) -> String {
        options.create_file_name(module)
    }

    fn generate_target_files(
        &self,
        options: &GreyScriptOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(options
            .runtime
            .iter()
            .map(|runtime| {
                OutputFile::new(
                    &runtime.file,
                    format!(
                        "{}{}{}",
                        runtime.header,
                        GreyScriptCodec::RUNTIME,
                        runtime.footer
                    ),
                )
            })
            .collect())
    }

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &GreyScriptOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        if !module.codecs.contains(Self::CODEC) {
            return Err(GenerationError::reject_by_language(
                self.name(),
                "writes the termbase codec; set `codecs = [\"termbase\"]`",
            ));
        }

        let layout = TermbaseLayout::new(module.schema, module.additions)
            .map_err(|error| Self::reject(module, error))?;
        let encoders: Vec<&str> = options.encoders.iter().map(String::as_str).collect();
        let decoders: Vec<&str> = options.decoders.iter().map(String::as_str).collect();
        let code = GreyScriptCodec::new(&layout, module.minor)
            .generate(&encoders, &decoders)
            .map_err(|error| Self::reject(module, error))?;
        let mut text = options.header.replace("{source}", &module.source);

        text.push_str(&code);

        for variant_set in &options.variant_sets {
            Self::write_variant_set(module, variant_set, &mut text)?;
        }

        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            text,
        )])
    }

    fn generate_protocol(
        &self,
        _module: &ProtocolModule<'_>,
        _options: &GreyScriptOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Err(GenerationError::reject_by_language(
            self.name(),
            "writes schemas, not protocols",
        ))
    }
}
