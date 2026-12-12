use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_CORE, TYPECAST_DECODE, TYPECAST_ENCODE};
use typecast_termbase_layout::{
    FieldPlan, FieldsPlan, MemberPlan, TermbaseLayout, TypeContent, VariantPlan,
};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{
    RuntimeItem, RustCodec, RustDeclarationBuilder, RustIdent, RustTypeMapper, ToLiteral,
};
use typedef_schema::{Field, FillSource, Payload, TypeDeclaration};

const TYPECAST_TERMBASE: &str = "typecast_termbase";
const TERMBASE: RuntimeItem = RuntimeItem::import(TYPECAST_TERMBASE, "", "Termbase");
const TERMBASE_READER: RuntimeItem = RuntimeItem::import(TYPECAST_TERMBASE, "", "TermbaseReader");
const TERMBASE_WRITER: RuntimeItem = RuntimeItem::import(TYPECAST_TERMBASE, "", "TermbaseWriter");
const TERMBASE_ERROR: RuntimeItem = RuntimeItem::path(TYPECAST_TERMBASE, "", "Error");
const TERMBASE_DECODE_FAILURE: RuntimeItem =
    RuntimeItem::path(TYPECAST_TERMBASE, "", "DecodeFailure");

pub struct TermbaseCodec<'a> {
    layout: &'a TermbaseLayout<'a>,
    rust: &'a RustTypeMapper<'a>,
}

impl<'a> TermbaseCodec<'a> {
    pub fn new(layout: &'a TermbaseLayout<'a>, rust: &'a RustTypeMapper<'a>) -> Self {
        Self { layout, rust }
    }

    fn generate_struct(
        &self,
        declaration: &TypeDeclaration,
        fields: &FieldsPlan<'_>,
    ) -> TokenStream2 {
        let [
            typecast_encode,
            termbase,
            termbase_writer,
            std_result,
            termbase_error,
            std_ok,
            typecast_decode,
            termbase_reader,
        ] = self.rust.runtime().items([
            TYPECAST_ENCODE,
            TERMBASE,
            TERMBASE_WRITER,
            STD_RESULT,
            TERMBASE_ERROR,
            STD_OK,
            TYPECAST_DECODE,
            TERMBASE_READER,
        ]);
        let ident = declaration.name.to_pascal_ident();
        let write = self.generate_fields_write(fields, |field| {
            let ident = field.name.to_snake_ident();

            quote!(&self.#ident)
        });
        let read = self.generate_fields_read(fields);
        let initializers = Self::generate_initializers(fields);
        let (writer, reader) = if fields.fields().next().is_some() {
            (quote!(writer), quote!(reader))
        } else {
            (quote!(_), quote!(_))
        };

        quote! {
            impl #typecast_encode<#termbase> for #ident {
                fn encode(&self, #writer: &mut #termbase_writer) -> #std_result<(), #termbase_error> {
                    #write
                    #std_ok(())
                }
            }

            impl #typecast_decode<#termbase> for #ident {
                fn decode(#reader: &mut #termbase_reader<'_>) -> #std_result<Self, #termbase_error> {
                    #read
                    #std_ok(Self { #initializers })
                }
            }
        }
    }

    fn generate_union(
        &self,
        declaration: &TypeDeclaration,
        variants: &[VariantPlan<'_>],
    ) -> TokenStream2 {
        let [
            std_err,
            typecast_encode,
            termbase,
            termbase_writer,
            std_result,
            termbase_error,
            std_ok,
            typecast_decode,
            termbase_reader,
            termbase_decode_failure,
        ] = self.rust.runtime().items([
            STD_ERR,
            TYPECAST_ENCODE,
            TERMBASE,
            TERMBASE_WRITER,
            STD_RESULT,
            TERMBASE_ERROR,
            STD_OK,
            TYPECAST_DECODE,
            TERMBASE_READER,
            TERMBASE_DECODE_FAILURE,
        ]);
        let ident = declaration.name.to_pascal_ident();
        let name = &declaration.name;
        let writes = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let guard = (plan.since > 0).then(|| {
                let since = plan.since.to_literal();
                let item = format!("{name}.{}", plan.variant.name);

                quote! {
                    if writer.minor() < #since {
                        return #std_err(writer.create_unavailable_error(#item, #since));
                    }
                }
            });
            let write = self.generate_fields_write(&plan.fields, |field| {
                let binding = field.name.to_binding_ident();

                quote!(#binding)
            });
            let pattern = Self::generate_pattern(plan);

            quote! {
                #pattern => {
                    #guard
                    writer.write_integer(#index);
                    #write
                }
            }
        });
        let reads = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let pattern = Self::generate_pattern(plan);
            let read = self.generate_fields_read(&plan.fields);

            quote! {
                #index => {
                    #read
                    #pattern
                }
            }
        });

        quote! {
            impl #typecast_encode<#termbase> for #ident {
                fn encode(&self, writer: &mut #termbase_writer) -> #std_result<(), #termbase_error> {
                    match self {
                        #(#writes)*
                    }
                    #std_ok(())
                }
            }

            impl #typecast_decode<#termbase> for #ident {
                fn decode(reader: &mut #termbase_reader<'_>) -> #std_result<Self, #termbase_error> {
                    let index: u32 = #typecast_decode::<#termbase>::decode(reader)?;
                    let mut read = || -> #std_result<Self, #termbase_error> {
                        #std_ok(match index {
                            #(#reads)*
                            index => {
                                return #std_err(#termbase_error::Decode(#termbase_decode_failure::UnknownVariant { index, name: #name }));
                            }
                        })
                    };
                    read().map_err(|error| error.with_variant(index))
                }
            }
        }
    }

    fn generate_enumeration(
        &self,
        declaration: &TypeDeclaration,
        members: &[MemberPlan<'_>],
    ) -> TokenStream2 {
        let [
            std_err,
            typecast_encode,
            termbase,
            termbase_writer,
            std_result,
            termbase_error,
            std_ok,
            typecast_decode,
            termbase_reader,
        ] = self.rust.runtime().items([
            STD_ERR,
            TYPECAST_ENCODE,
            TERMBASE,
            TERMBASE_WRITER,
            STD_RESULT,
            TERMBASE_ERROR,
            STD_OK,
            TYPECAST_DECODE,
            TERMBASE_READER,
        ]);
        let ident = declaration.name.to_pascal_ident();
        let failure = format!("is {{}}, not a member of `{}`", declaration.name);
        let guards = members.iter().filter(|plan| plan.since > 0).map(|plan| {
            let member = plan.member.name.to_pascal_ident();
            let since = plan.since.to_literal();
            let item = format!("{}.{}", declaration.name, plan.member.name);

            quote! {
                if *self == Self::#member && writer.minor() < #since {
                    return #std_err(writer.create_unavailable_error(#item, #since));
                }
            }
        });

        quote! {
            impl #typecast_encode<#termbase> for #ident {
                fn encode(&self, writer: &mut #termbase_writer) -> #std_result<(), #termbase_error> {
                    #(#guards)*
                    writer.write_integer(u32::from(*self));
                    #std_ok(())
                }
            }

            impl #typecast_decode<#termbase> for #ident {
                fn decode(reader: &mut #termbase_reader<'_>) -> #std_result<Self, #termbase_error> {
                    let value: u32 = #typecast_decode::<#termbase>::decode(reader)?;
                    Self::try_from(value).map_err(|value| reader.create_error(format_args!(#failure, value)))
                }
            }
        }
    }

    fn generate_pattern(plan: &VariantPlan<'_>) -> TokenStream2 {
        let variant = plan.variant.name.to_pascal_ident();

        match plan.variant.payload {
            Payload::Fields(_) => {
                let bindings = plan.fields.fields().map(|field| {
                    let binding = field.field.name.to_binding_ident();

                    RustDeclarationBuilder::generate_field_init(
                        &field.field.name.to_snake_ident(),
                        &quote!(#binding),
                    )
                });

                quote!(Self::#variant { #(#bindings),* })
            }
            Payload::Unit | Payload::Value(_) => quote!(Self::#variant),
        }
    }

    fn generate_fields_write(
        &self,
        fields: &FieldsPlan<'_>,
        access: impl Fn(&Field) -> TokenStream2,
    ) -> TokenStream2 {
        let [typecast_encode, termbase] = self.rust.runtime().items([TYPECAST_ENCODE, TERMBASE]);
        let writes = fields.fields().map(|field| {
            let value = access(field.field);
            let write = if field.is_unit_list {
                quote! { writer.write_units(#value)?; }
            } else {
                quote! { #typecast_encode::<#termbase>::encode(#value, writer)?; }
            };

            match field.since {
                0 => write,
                since => {
                    let since = since.to_literal();

                    quote! {
                        if writer.minor() >= #since {
                            #write
                        }
                    }
                }
            }
        });

        quote! { #(#writes)* }
    }

    fn generate_fields_read(&self, fields: &FieldsPlan<'_>) -> TokenStream2 {
        let [typecast_decode, termbase] = self.rust.runtime().items([TYPECAST_DECODE, TERMBASE]);
        let reads = fields.fields().map(|field| {
            let binding = field.field.name.to_binding_ident();
            let name = &field.field.name;
            let ty = self.rust.map_type(&field.ty);
            let read = if field.is_unit_list {
                quote!(reader.read_units()?)
            } else {
                quote!(#typecast_decode::<#termbase>::decode(reader)?)
            };

            if field.since == 0 {
                return quote! {
                    reader.enter_field(#name);
                    let #binding: #ty = #read;
                    reader.exit();
                };
            }

            let since = field.since.to_literal();
            let absent = self.generate_absent_value(fields, field);

            quote! {
                let #binding: #ty = if reader.minor() >= #since {
                    reader.enter_field(#name);
                    let value = #read;
                    reader.exit();
                    value
                } else {
                    #absent
                };
            }
        });

        quote! { #(#reads)* }
    }

    /// The value of a field the data's minor doesn't have: its fill, else its default; the layout requires one.
    fn generate_absent_value(
        &self,
        fields: &FieldsPlan<'_>,
        field: &FieldPlan<'_>,
    ) -> TokenStream2 {
        let schema = self.layout.schema();
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.field.ty)
                .expect("a fill literal has the field's type");

            self.rust.map_value(&value, &field.ty)
        };

        match &field.field.fill {
            None => {
                let default = field
                    .default
                    .as_ref()
                    .expect("the layout requires a default or a fill of a later minor's field");

                self.rust.map_value(default, &field.ty)
            }
            Some(FillSource::Constant(literal)) => map_literal(literal),
            Some(FillSource::Copy(source)) => {
                let source_field = fields
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source = source.to_binding_ident();

                if self.rust.resolve_derives(&source_field.ty).copy {
                    quote!(#source)
                } else {
                    quote!(#source.clone())
                }
            }
            Some(FillSource::Map {
                field: source,
                values,
            }) => {
                let source_field = fields
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let binding = source.to_binding_ident();
                let branches = values.iter().map(|(from, to)| {
                    let from = schema
                        .resolve_value(from, &source_field.field.ty)
                        .expect("a map key has the source field's type");
                    let pattern = self.rust.map_value(&from, &source_field.ty);
                    let value = map_literal(to);

                    quote!(#pattern => #value,)
                });

                quote!(match #binding { #(#branches)* })
            }
        }
    }

    fn generate_initializers(fields: &FieldsPlan<'_>) -> TokenStream2 {
        let initializers = fields.fields().map(|field| {
            let binding = field.field.name.to_binding_ident();

            RustDeclarationBuilder::generate_field_init(
                &field.field.name.to_snake_ident(),
                &quote!(#binding),
            )
        });

        quote!(#(#initializers),*)
    }
}

impl RustCodec for TermbaseCodec<'_> {
    fn list_runtime_crates(&self) -> Vec<&'static str> {
        vec![TYPECAST_CORE, TYPECAST_TERMBASE]
    }

    fn generate_type_items(&self, declaration: &TypeDeclaration) -> TokenStream2 {
        let plan = self
            .layout
            .find_type(&declaration.name)
            .expect("the layout has every declared type");

        match &plan.content {
            TypeContent::Struct(fields) => self.generate_struct(declaration, fields),
            TypeContent::Union(variants) => self.generate_union(declaration, variants),
            TypeContent::Enumeration(members) => self.generate_enumeration(declaration, members),
        }
    }
}
