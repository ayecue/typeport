mod enumeration;
mod fields;
mod union;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::RustImportMinorBuilder;
use typecast_rs::runtime::{
    TYPECAST_CORE, TYPECAST_DECODE, TYPECAST_ENCODE, TYPECAST_VALIDATED_DECODE,
};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT, TYPEDEF_VALIDATION};
use typedef_rs::{RustCodec, RustIdent, RustTypeMapper, RustValidation, ToLiteral};
use typedef_schema::{AdditionTable, Payload, TypeDeclaration, TypeKind, TypeShape};

use self::fields::JsonFieldsCodec;
use crate::runtime::{
    JSON, JSON_DECODE_FAILURE, JSON_ENCODE_FAILURE, JSON_ERROR, JSON_OFFSET, JSON_READER,
    JSON_STRUCT, JSON_WRITER, TYPECAST_JSON,
};

pub struct JsonCodec<'a> {
    rust: &'a RustTypeMapper<'a>,
    validation: &'a RustValidation<'a>,
    additions: &'a AdditionTable,
    import_minors: RustImportMinorBuilder<'a>,
}

impl<'a> JsonCodec<'a> {
    pub fn new(
        rust: &'a RustTypeMapper<'a>,
        validation: &'a RustValidation<'a>,
        additions: &'a AdditionTable,
    ) -> Self {
        Self {
            rust,
            validation,
            additions,
            import_minors: RustImportMinorBuilder::new(rust.schema(), additions, rust.runtime()),
        }
    }

    fn generate_structure(&self, declaration: &TypeDeclaration) -> TokenStream2 {
        let [
            json_struct,
            json_writer,
            std_result,
            json_error,
            std_ok,
            json_reader,
            json_offset,
            typecast_encode,
            json,
            typecast_decode,
        ] = self.rust.runtime().items([
            JSON_STRUCT,
            JSON_WRITER,
            STD_RESULT,
            JSON_ERROR,
            STD_OK,
            JSON_READER,
            JSON_OFFSET,
            TYPECAST_ENCODE,
            JSON,
            TYPECAST_DECODE,
        ]);
        let ident = declaration.name.to_pascal_ident();
        let fields = self.rust.schema().resolve_struct_fields(declaration);
        let codec = JsonFieldsCodec::new(self, &fields);
        let fields_ident = JsonFieldsCodec::to_fields_ident(&declaration.name);
        let encode = codec.generate_encode(|field| {
            let ident = field.name.to_snake_ident();

            quote!(&self.#ident)
        });
        let fields_struct = codec.generate_fields_struct(&fields_ident);
        let initializers = codec.generate_initializers();
        let read_object = self.generate_read_object(
            &quote!(fields.decode_field(key, reader)?),
            declaration.message_name(),
        );
        let validated_decode = self.generate_validated_decode(&ident);
        let (reader, object) = if codec.requires_object() {
            (quote!(reader), quote!(object))
        } else {
            (quote!(_), quote!(_))
        };

        quote! {
            #fields_struct

            impl #json_struct for #ident {
                type FieldTable = #fields_ident;

                fn encode_fields(&self, writer: &mut #json_writer) -> #std_result<(), #json_error> {
                    #encode
                    #std_ok(())
                }

                fn decode_field(fields: &mut #fields_ident, key: &str, reader: &mut #json_reader<'_>) -> #std_result<bool, #json_error> {
                    fields.decode_field(key, reader)
                }

                fn finish_fields(fields: #fields_ident, #reader: &#json_reader<'_>, #object: #json_offset) -> #std_result<Self, #json_error> {
                    #std_ok(Self { #initializers })
                }
            }

            impl #typecast_encode<#json> for #ident {
                fn encode(&self, writer: &mut #json_writer) -> #std_result<(), #json_error> {
                    writer.begin_object();
                    #json_struct::encode_fields(self, writer)?;
                    writer.end_object();
                    #std_ok(())
                }
            }

            impl #typecast_decode<#json> for #ident {
                fn decode(reader: &mut #json_reader<'_>) -> #std_result<Self, #json_error> {
                    let object = reader.begin_value()?;
                    let mut fields = #fields_ident::default();
                    #read_object
                    #json_struct::finish_fields(fields, reader, object)
                }
            }

            #validated_decode
        }
    }

    fn resolve_validation(&self, shape: &TypeShape<'_>) -> (TokenStream2, TokenStream2) {
        let typedef_validation = self.rust.runtime().item(TYPEDEF_VALIDATION);

        if !self.validation.requires(shape) {
            return (TokenStream2::new(), quote!(&#typedef_validation::Any));
        }

        let validation = self.validation.generate_validation(shape);

        (
            quote!(const VALIDATION: #typedef_validation = #validation;),
            quote!(&VALIDATION),
        )
    }

    fn generate_validated_decode(&self, ident: &syn::Ident) -> TokenStream2 {
        let [
            typecast_validated_decode,
            json,
            json_reader,
            typedef_validation,
            std_result,
            json_error,
            typecast_decode,
        ] = self.rust.runtime().items([
            TYPECAST_VALIDATED_DECODE,
            JSON,
            JSON_READER,
            TYPEDEF_VALIDATION,
            STD_RESULT,
            JSON_ERROR,
            TYPECAST_DECODE,
        ]);

        quote! {
            impl #typecast_validated_decode<#json> for #ident {
                fn decode_with_validation(
                    reader: &mut #json_reader<'_>,
                    _: &#typedef_validation,
                ) -> #std_result<Self, #json_error> {
                    #typecast_decode::<#json>::decode(reader)
                }
            }
        }
    }

    pub(super) fn generate_read_object(
        &self,
        decode_field: &TokenStream2,
        name: &str,
    ) -> TokenStream2 {
        let [std_ok, std_err, json_decode_failure] =
            self.rust
                .runtime()
                .items([STD_OK, STD_ERR, JSON_DECODE_FAILURE]);

        quote! {
            reader.read_object(|reader, key| {
                if #decode_field {
                    return #std_ok(true);
                }
                if reader.rejects_unknown_fields() {
                    return #std_err(reader.fail_key(#json_decode_failure::UnknownField {
                        field: key.to_owned(),
                        name: #name,
                    }));
                }
                #std_ok(false)
            })?;
        }
    }

    fn generate_version_guard(&self, minor: u16) -> Option<TokenStream2> {
        let [std_err, json_error, json_encode_failure] =
            self.rust
                .runtime()
                .items([STD_ERR, JSON_ERROR, JSON_ENCODE_FAILURE]);

        (minor > 0).then(|| {
            let minor = minor.to_literal();

            quote! {
                if writer.minor() < #minor {
                    return #std_err(#json_error::Encode(#json_encode_failure::Unavailable));
                }
            }
        })
    }
}

impl RustCodec for JsonCodec<'_> {
    fn generate_type_items(&self, declaration: &TypeDeclaration) -> TokenStream2 {
        match &declaration.kind {
            TypeKind::Struct { .. } => self.generate_structure(declaration),
            TypeKind::Union(variants) => self.generate_union(declaration, variants),
            TypeKind::Enumeration(members) => self.generate_enumeration(declaration, members),
        }
    }

    fn list_runtime_crates(&self) -> Vec<&'static str> {
        vec![TYPECAST_CORE, TYPECAST_JSON]
    }

    fn list_declared_names(&self, declaration: &TypeDeclaration) -> Vec<String> {
        match &declaration.kind {
            TypeKind::Struct { .. } => {
                vec![JsonFieldsCodec::to_fields_ident(&declaration.name).to_string()]
            }
            TypeKind::Union(variants) => variants
                .iter()
                .filter(|variant| matches!(variant.payload, Payload::Fields(_)))
                .map(|variant| {
                    JsonFieldsCodec::to_fields_ident(&format!(
                        "{}{}",
                        declaration.name, variant.name
                    ))
                    .to_string()
                })
                .collect(),
            TypeKind::Enumeration(_) => Vec::new(),
        }
    }
}
