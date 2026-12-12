use duplex_protocol::{MessagePlan, Plan, Role};
use oxc_ast::ast::Statement;
use typecast_binary_layout::TypeContent;
use typecast_binary_layout_ts::{ENCODE_ERROR, ENCODE_FAILURE};
use typedef_ts::{BODY_KEY, FIELD_METADATA_TYPE, Import, MEMBER_METADATA_TYPE, TAG_TYPE, Ts};

use super::{Content, Module};
use crate::declaration::{MigrationClass, NEWER, OLDER, RoleDeclarationBuilder};

const MESSAGE: &str = "Message";
const PATTERN: &str = "Pattern";
pub(super) const TYPEDEF_CORE: &str = "@typeport/typedef-core";
pub(super) const TYPECAST_BINARY: &str = "@typeport/typecast-binary";
const BINARY_READER: &str = "BinaryReader";
const BINARY_WRITER: &str = "BinaryWriter";
const TYPECAST_NAMES: [&str; 4] = [BINARY_READER, BINARY_WRITER, ENCODE_ERROR, ENCODE_FAILURE];
const TYPEDEF_NAMES: [&str; 5] = [
    TAG_TYPE,
    BODY_KEY,
    FIELD_METADATA_TYPE,
    MEMBER_METADATA_TYPE,
    PATTERN,
];

impl Module<'_> {
    pub(super) fn collect_core_imports(&self, plan: &Plan<'_>) -> Vec<Import> {
        let mut core = Vec::new();

        if self.declares_types() {
            core.extend([
                Import::new_value(BINARY_READER),
                Import::new_value(BINARY_WRITER),
            ]);
            if !plan.layout.requirements().patterns().is_empty() {
                core.push(Import::new_value(PATTERN));
            }
        }

        let has_messages = self.declares_types()
            && plan
                .protocol
                .as_ref()
                .is_some_and(|protocol| !protocol.messages.is_empty());
        let has_matching_content = |predicate: fn(&TypeContent<'_>) -> bool| {
            self.declares_types()
                && plan
                    .layout
                    .types()
                    .iter()
                    .any(|plan| predicate(&plan.content))
        };
        let has_fields = has_messages
            || has_matching_content(|content| {
                matches!(content, TypeContent::Struct(_) | TypeContent::Union(_))
            });
        let has_members =
            has_matching_content(|content| matches!(content, TypeContent::Enumeration(_)));

        if has_fields || has_members {
            core.push(Import::new_type_only(TAG_TYPE));
        }

        if has_fields {
            core.push(Import::new_value(BODY_KEY));
            core.push(Import::new_type_only(FIELD_METADATA_TYPE));
        }

        if has_members {
            core.push(Import::new_type_only(MEMBER_METADATA_TYPE));
        }

        if self.declares_types() && Self::has_gated_items(plan) {
            core.extend([
                Import::new_value(ENCODE_ERROR),
                Import::new_value(ENCODE_FAILURE),
            ]);
        }

        if let Some(protocol) = plan.protocol.as_ref().filter(|_| self.declares_types()) {
            let messages = &protocol.messages;

            if !messages.is_empty() {
                core.push(Import::new_value(MESSAGE));
            }

            let contains_message =
                |predicate: fn(&MessagePlan<'_>) -> bool| messages.iter().any(predicate);

            if contains_message(|message| message.response_value().is_some()) {
                core.push(Import::new_type_only("ValueResponse"));
            }

            if contains_message(|message| message.response_stream().is_some()) {
                core.push(Import::new_type_only("StreamResponse"));
            }

            if contains_message(|message| message.stream.is_some()) {
                core.push(Import::new_type_only("StreamExchange"));
            }

            if protocol
                .collect_inbound_messages(Role::Client)
                .next()
                .is_some()
            {
                core.push(Import::new_value("Capabilities"));
            }
        }

        if let (Content::Role(role), Some(protocol)) = (self.content, &plan.protocol) {
            let has_router = RoleDeclarationBuilder::has_router(protocol.select_role(role));

            core.push(Import::new_value("Channel"));

            if has_router {
                core.push(Import::new_value("Router"));
            }

            core.extend([
                Import::new_type_only("ChannelOptions"),
                Import::new_type_only("Driver"),
                Import::new_type_only("Transport"),
            ]);
            if has_router {
                core.extend([
                    Import::new_type_only("Inbound"),
                    Import::new_type_only("NextHandler"),
                    Import::new_type_only("Reply"),
                    Import::new_type_only("RouteContext"),
                    Import::new_type_only("RouteResult"),
                ]);
            }

            let inbound_messages: Vec<_> = protocol
                .select_role(role)
                .collect_inbound_messages()
                .collect();

            if inbound_messages
                .iter()
                .any(|message| message.stream.is_some())
            {
                core.push(Import::new_type_only("IncomingStream"));
            }

            if inbound_messages
                .iter()
                .any(|message| message.response_stream().is_some())
            {
                core.push(Import::new_type_only("ResponseWriter"));
            }
        }

        let value_imports: Vec<String> = core
            .iter()
            .filter(|import| !import.type_only)
            .map(|import| import.name.clone())
            .collect();

        core.retain(|import| !import.type_only || !value_imports.contains(&import.name));

        core
    }

    pub(super) fn has_gated_items(plan: &Plan<'_>) -> bool {
        plan.layout.types().iter().any(|plan| match &plan.content {
            TypeContent::Struct(_) => false,
            TypeContent::Union(variants) => variants.iter().any(|variant| variant.since > 0),
            TypeContent::Enumeration(members) => members.iter().any(|member| member.since > 0),
        })
    }

    pub(super) fn generate_imports<'t>(&self, ts: &Ts<'t>, plan: &Plan<'_>) -> Vec<Statement<'t>> {
        if let Some(migration) = self.migration {
            let core_imports = MigrationClass::generate_imports()
                .into_iter()
                .map(|(name, type_only)| {
                    if type_only {
                        Import::new_type_only(name)
                    } else {
                        Import::new_value(name)
                    }
                })
                .collect();

            return vec![
                ts.create_import(core_imports, self.core),
                ts.create_namespace_import(OLDER, migration.older_module),
                ts.create_namespace_import(NEWER, migration.newer_module),
            ];
        }

        let (typedef, core): (Vec<Import>, Vec<Import>) = self
            .collect_core_imports(plan)
            .into_iter()
            .partition(|import| TYPEDEF_NAMES.contains(&import.name.as_str()));
        let (typecast, core): (Vec<Import>, Vec<Import>) = core
            .into_iter()
            .partition(|import| TYPECAST_NAMES.contains(&import.name.as_str()));
        let mut imports = Vec::new();

        for (package_imports, source) in [
            (core, self.core),
            (typecast, TYPECAST_BINARY),
            (typedef, TYPEDEF_CORE),
        ] {
            if !package_imports.is_empty() {
                imports.push(ts.create_import(package_imports, source));
            }
        }

        imports
    }
}
