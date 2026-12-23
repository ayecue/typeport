use duplex_protocol::{
    MessageMigration, MessagePlan, MessageSegment, MigrationPlan, Plan, ProtocolPlan, Role, Symbol,
};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Ident, Path};
use typecast_binary_layout_rs::BinaryTypeMapper;
use typecast_binary_rs::Binary;
use typecast_rs::runtime::{TYPECAST_CODEC, TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_ERR, STD_NONE, STD_OK, STD_OPTION, STD_RESULT, STD_SOME};
use typedef_rs::{
    ImportModuleTable, RuntimeImportTable, RustIdent, RustMigrationBuilder, ToLiteral,
};
use typedef_schema::{Direction, Rewrite, TypeShape};

use super::names::SymbolIdent;
use crate::runtime::{
    DUPLEX_CHANNEL, DUPLEX_DRIVER, DUPLEX_ERROR_CODE, DUPLEX_MESSAGE_SEGMENT, DUPLEX_MIGRATION,
    DUPLEX_ROLE,
};

pub struct Side<'a> {
    protocol: &'a ProtocolPlan<'a>,
    path: &'a Path,
    types: BinaryTypeMapper<'a>,
}

impl<'a> Side<'a> {
    pub fn new(
        plan: &'a Plan<'a>,
        path: &'a Path,
        imports: &'a ImportModuleTable,
        runtime: &'a RuntimeImportTable,
    ) -> Option<Self> {
        Some(Self {
            protocol: plan.protocol.as_ref()?,
            path,
            types: BinaryTypeMapper::new(&Binary, &plan.layout, Some(path), runtime)
                .with_imports(imports),
        })
    }

    fn generate_peer(&self, role: Role) -> TokenStream2 {
        let path = self.path;
        let peer = self
            .protocol
            .protocol
            .find_peer(role)
            .name
            .to_pascal_ident();

        quote!(#path::#peer)
    }
}

pub struct MigrationBuilder<'a> {
    plan: MigrationPlan<'a, 'a>,
    older_side: Side<'a>,
    newer_side: Side<'a>,
    imports: Option<&'a ImportModuleTable>,
}

struct SegmentRewrite<'p, 'd> {
    migration: &'p MessageMigration<'p, 'd>,
    segment: MessageSegment,
    direction: Direction,
    rewrite: Option<Rewrite<&'p TypeShape<'d>>>,
}

impl<'a> MigrationBuilder<'a> {
    pub fn new(plan: MigrationPlan<'a, 'a>, older_side: Side<'a>, newer_side: Side<'a>) -> Self {
        Self {
            plan,
            older_side,
            newer_side,
            imports: None,
        }
    }

    fn runtime(&self) -> &'a RuntimeImportTable {
        self.newer_side.types.rust().runtime()
    }

    pub fn with_imports(mut self, imports: &'a ImportModuleTable) -> Self {
        self.imports = Some(imports);

        self
    }

    fn migration_idents(&self) -> (Ident, Ident) {
        let protocol = self.newer_side.protocol.protocol;
        let from_major = self.older_side.protocol.version.major;
        let name = Symbol::Migration(protocol, from_major).to_pascal();

        (name.to_ident(), format_ident!("{name}Rewrite"))
    }

    pub fn list_declared_names(&self) -> Vec<String> {
        let (trait_ident, rewrite_ident) = self.migration_idents();

        vec![trait_ident.to_string(), rewrite_ident.to_string()]
    }

    pub fn generate(&self) -> TokenStream2 {
        let [
            typecast_decode,
            typecast_encode,
            std_some,
            duplex_driver,
            typecast_codec,
            duplex_channel,
            duplex_migration,
        ] = self.runtime().items([
            TYPECAST_DECODE,
            TYPECAST_ENCODE,
            STD_SOME,
            DUPLEX_DRIVER,
            TYPECAST_CODEC,
            DUPLEX_CHANNEL,
            DUPLEX_MIGRATION,
        ]);
        let (trait_ident, rewrite_ident) = self.migration_idents();
        let conversions = RustMigrationBuilder::new(
            &self.plan.types,
            self.older_side.path,
            self.newer_side.path,
            self.runtime(),
        );
        let conversions = match self.imports {
            Some(imports) => conversions.with_imports(imports),
            None => conversions,
        };
        let segment_rewrites = self.collect_segment_rewrites();
        let methods: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| self.generate_method(segment_rewrite, &conversions))
            .collect();
        let type_methods = conversions.generate_methods(&self.plan.resolve_conversions());
        let migration_cases: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| self.generate_rewrite_case(segment_rewrite))
            .chain(self.generate_passthrough_cases())
            .collect();
        let codec_bounds: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| {
                let (from_type, to_type) = self.generate_types(segment_rewrite);

                quote! {
                    #from_type: #typecast_decode<C>,
                    #to_type: #typecast_encode<C>,
                }
            })
            .collect();
        let generate_provider = |side: &Side<'_>| side.generate_peer(Role::Provider);
        let (older_provider, newer_provider) = (
            generate_provider(&self.older_side),
            generate_provider(&self.newer_side),
        );
        let mut older_ids: Vec<((u32, u32), Vec<TokenStream2>)> = Vec::new();

        for migration in &self.plan.messages {
            let role = self.generate_role(migration.older_message.message.receiver);
            let ids = (migration.newer_message.id, migration.older_message.id);

            match older_ids
                .iter_mut()
                .find(|(candidate, _)| *candidate == ids)
            {
                Some((_, roles)) => roles.push(role),
                None => older_ids.push((ids, vec![role])),
            }
        }

        let older_messages: Vec<TokenStream2> = older_ids
            .into_iter()
            .map(|((newer_id, older_id), roles)| {
                let (newer_id, older_id) = (newer_id.to_literal(), older_id.to_literal());

                quote! { (#(#roles)|*, #newer_id) => #std_some(#older_id), }
            })
            .collect();

        let migrate = self.generate_migrate(!segment_rewrites.is_empty(), &migration_cases);
        let find_older_message = self.generate_find_older_message(&older_messages);

        quote! {
            pub trait #trait_ident: 'static {
                #(#methods)*

                #(#type_methods)*

                fn attach<D: #duplex_driver, C: #typecast_codec>(
                    self,
                    channel: &#duplex_channel<#newer_provider, D, C>,
                )
                where
                    Self: Sized,
                    #(#codec_bounds)*
                {
                    channel.migrate(#rewrite_ident(self));
                }
            }

            struct #rewrite_ident<M>(M);

            impl<M: #trait_ident, C: #typecast_codec> #duplex_migration<C> for #rewrite_ident<M>
            where
                #(#codec_bounds)*
            {
                type Older = #older_provider;
                type Newer = #newer_provider;

                #migrate

                #find_older_message
            }
        }
    }

    fn generate_migrate(&self, has_rewrites: bool, cases: &[TokenStream2]) -> TokenStream2 {
        let [
            std_err,
            duplex_error_code,
            duplex_message_segment,
            duplex_role,
            typecast_codec,
            std_result,
        ] = self.runtime().items([
            STD_ERR,
            DUPLEX_ERROR_CODE,
            DUPLEX_MESSAGE_SEGMENT,
            DUPLEX_ROLE,
            TYPECAST_CODEC,
            STD_RESULT,
        ]);
        let version_error = quote!(#std_err(#duplex_error_code::UnsupportedVersion));
        let (reader, writer) = if has_rewrites {
            (quote!(reader), quote!(writer))
        } else {
            (quote!(_), quote!(_))
        };
        let (segment, receiver, type_id, body) = if cases.is_empty() {
            (quote!(_), quote!(_), quote!(_), version_error)
        } else {
            (
                quote!(segment),
                quote!(receiver),
                quote!(type_id),
                quote! {
                    match (receiver, segment, type_id) {
                        #(#cases)*
                        _ => #version_error,
                    }
                },
            )
        };

        quote! {
            fn migrate(
                &self,
                #segment: #duplex_message_segment,
                #receiver: #duplex_role,
                #type_id: u32,
                #reader: &mut <C as #typecast_codec>::Reader<'_>,
                #writer: &mut <C as #typecast_codec>::Writer,
            ) -> #std_result<u32, #duplex_error_code> {
                #body
            }
        }
    }

    fn generate_find_older_message(&self, cases: &[TokenStream2]) -> TokenStream2 {
        let [duplex_role, std_option, std_none] =
            self.runtime().items([DUPLEX_ROLE, STD_OPTION, STD_NONE]);

        if cases.is_empty() {
            return quote! {
                fn find_older_message(&self, _: #duplex_role, _: u32) -> #std_option<u32> {
                    #std_none
                }
            };
        }

        quote! {
            fn find_older_message(&self, receiver: #duplex_role, type_id: u32) -> #std_option<u32> {
                match (receiver, type_id) {
                    #(#cases)*
                    _ => #std_none,
                }
            }
        }
    }

    fn generate_passthrough_cases(&self) -> Vec<TokenStream2> {
        let std_ok = self.runtime().item(STD_OK);

        self.plan
            .messages
            .iter()
            .flat_map(|migration| {
                let role = self.generate_role(migration.older_message.message.receiver);

                migration.passthrough_segments.iter().map(move |&segment| {
                    let is_up = Self::is_upcast(migration, segment);
                    let (from_id, to_id) = if is_up {
                        (migration.older_message.id, migration.newer_message.id)
                    } else {
                        (migration.newer_message.id, migration.older_message.id)
                    };
                    let (from_id, to_id) = (from_id.to_literal(), to_id.to_literal());
                    let segment = self.generate_segment(segment);

                    quote! {
                        (#role, #segment, #from_id) => #std_ok(#to_id),
                    }
                })
            })
            .collect()
    }

    fn collect_segment_rewrites(&self) -> Vec<SegmentRewrite<'_, 'a>> {
        self.plan
            .messages
            .iter()
            .flat_map(|migration| {
                let segment_rewrite = SegmentRewrite {
                    migration,
                    segment: MessageSegment::Message,
                    direction: migration.message.direction,
                    rewrite: None,
                };
                let segments =
                    migration
                        .segments
                        .iter()
                        .map(move |(segment, migrate)| SegmentRewrite {
                            migration,
                            segment: *segment,
                            direction: migrate.direction,
                            rewrite: Some(*migrate),
                        });

                std::iter::once(segment_rewrite).chain(segments)
            })
            .collect()
    }

    fn is_upcast(migration: &MessageMigration<'_, '_>, segment: MessageSegment) -> bool {
        let is_up = migration.message.direction == Direction::Up;

        is_up != segment.is_response()
    }

    fn generate_role(&self, role: Role) -> TokenStream2 {
        let duplex_role = self.runtime().item(DUPLEX_ROLE);

        match role {
            Role::Client => quote!(#duplex_role::Client),
            Role::Provider => quote!(#duplex_role::Provider),
        }
    }

    fn generate_segment(&self, segment: MessageSegment) -> TokenStream2 {
        let duplex_message_segment = self.runtime().item(DUPLEX_MESSAGE_SEGMENT);
        let variant = format_ident!("{}", segment.to_pascal());

        quote!(#duplex_message_segment::#variant)
    }

    fn select_side(&self, is_newer: bool) -> &Side<'a> {
        if is_newer {
            &self.newer_side
        } else {
            &self.older_side
        }
    }

    fn generate_message_type(side: &Side<'_>, plan: &MessagePlan<'_>) -> TokenStream2 {
        let path = side.path;
        let ident = plan.message.name.to_pascal_ident();

        if BinaryTypeMapper::has_borrowed_fields(&plan.body) {
            quote!(#path::#ident<'static>)
        } else {
            quote!(#path::#ident)
        }
    }

    fn generate_types(
        &self,
        segment_rewrite: &SegmentRewrite<'_, '_>,
    ) -> (TokenStream2, TokenStream2) {
        let (from_side, to_side) = (
            self.select_side(segment_rewrite.direction.is_from_newer()),
            self.select_side(!segment_rewrite.direction.is_from_newer()),
        );

        match segment_rewrite.rewrite {
            None => {
                let message_rewrite = segment_rewrite.migration.message;

                (
                    Self::generate_message_type(from_side, message_rewrite.from),
                    Self::generate_message_type(to_side, message_rewrite.to),
                )
            }
            Some(migrate) => (
                from_side.types.rust().map_type(migrate.from),
                to_side.types.rust().map_type(migrate.to),
            ),
        }
    }

    fn generate_rewrite_case(&self, segment_rewrite: &SegmentRewrite<'_, '_>) -> TokenStream2 {
        let [typecast_decode, duplex_error_code, typecast_encode, std_ok] =
            self.runtime()
                .items([TYPECAST_DECODE, DUPLEX_ERROR_CODE, TYPECAST_ENCODE, STD_OK]);
        let migration = segment_rewrite.migration;
        let role = self.generate_role(migration.older_message.message.receiver);
        let segment = self.generate_segment(segment_rewrite.segment);
        let (from_id, to_id) = if segment_rewrite.direction.is_from_newer() {
            (migration.newer_message.id, migration.older_message.id)
        } else {
            (migration.older_message.id, migration.newer_message.id)
        };
        let (from_id, to_id) = (from_id.to_literal(), to_id.to_literal());
        let (from_type, _) = self.generate_types(segment_rewrite);
        let mut read = quote!(#typecast_decode::<C>::decode(reader));
        let mut write = quote!(#typecast_encode::<C>::encode(&value, writer));
        if let Some(rewrite) = segment_rewrite.rewrite {
            let types = &self
                .select_side(segment_rewrite.direction.is_from_newer())
                .types;
            if let Some(layout) = types.string_layout(rewrite.from) {
                read = quote!(C::read_with_layout(reader, #layout, #typecast_decode::<C>::decode));
            }
            if let Some(layout) = types.string_layout(rewrite.to) {
                write = quote!(C::write_with_layout(writer, #layout, |writer| #write));
            }
        }
        let method =
            Symbol::MigrateMethod(migration.newer_message.message, segment_rewrite.segment)
                .to_snake_ident();

        quote! {
            (#role, #segment, #from_id) => {
                let value: #from_type = #read
                    .map_err(|_| #duplex_error_code::MalformedMessage)?;
                let value = self.0.#method(value)?;
                #write
                    .map_err(#duplex_error_code::from_migration_error)?;
                #std_ok(#to_id)
            }
        }
    }

    fn generate_method(
        &self,
        segment_rewrite: &SegmentRewrite<'_, '_>,
        conversions: &RustMigrationBuilder<'_>,
    ) -> TokenStream2 {
        let [std_ok, std_result, duplex_error_code] =
            self.runtime()
                .items([STD_OK, STD_RESULT, DUPLEX_ERROR_CODE]);
        let migration = segment_rewrite.migration;
        let method =
            Symbol::MigrateMethod(migration.newer_message.message, segment_rewrite.segment)
                .to_snake_ident();
        let (from_type, to_type) = self.generate_types(segment_rewrite);
        let (body, parameter) = match segment_rewrite.rewrite {
            None => {
                let message_rewrite = migration.message;
                let body = message_rewrite.automatic.then(|| {
                    let fields = conversions.convert_fields(
                        message_rewrite.direction,
                        &MigrationPlan::collect_fields(message_rewrite.from),
                        (
                            &MigrationPlan::to_path(message_rewrite.to),
                            &MigrationPlan::collect_fields(message_rewrite.to),
                        ),
                        &|field| quote!(message.#field),
                        true,
                    );
                    let to_path = self
                        .select_side(!message_rewrite.direction.is_from_newer())
                        .path;
                    let ident = message_rewrite.to.message.name.to_pascal_ident();

                    quote! {{ #std_ok(#to_path::#ident { #fields }) }}
                });
                let parameter = if body.is_some() && message_rewrite.from.body.is_empty() {
                    quote!(_message)
                } else {
                    quote!(message)
                };

                (body, parameter)
            }
            Some(migrate) => {
                let body = migrate.automatic.then(|| {
                    let value = conversions.convert(
                        migrate.direction,
                        migrate.from,
                        migrate.to,
                        &quote!(value),
                        false,
                    );

                    quote! {{ #std_ok(#value) }}
                });

                (body, quote!(value))
            }
        };
        let terminator = body.is_none().then(|| quote!(;));

        quote! {
            /// # Errors
            ///
            /// Fails with the error code that the message fails as when it doesn't migrate.
            fn #method(&self, #parameter: #from_type) -> #std_result<#to_type, #duplex_error_code>
            #body
            #terminator
        }
    }
}
