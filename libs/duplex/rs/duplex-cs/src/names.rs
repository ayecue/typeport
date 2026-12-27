use duplex_protocol::{Message, Plan, Protocol, Role, Symbol};
use typedef_cs::{CsNameTable, CsNamespaceTable, CsText};

use crate::declarations::DeclarationBuilder;

pub(crate) struct NameTable;

impl NameTable {
    pub(crate) fn verify(
        plan: &Plan<'_>,
        protocol: &Protocol,
        role: Role,
        namespace: &str,
        imports: &CsNamespaceTable,
    ) -> Result<(), String> {
        let schema = plan.definition.schema();
        let peer = protocol.find_peer(role);
        let handshake = &protocol.handshake;
        let properties = protocol
            .messages()
            .iter()
            .flat_map(|message| schema.flatten_fields(&message.fields))
            .map(|field| &field.ty);
        let payloads = handshake
            .open
            .iter()
            .chain(handshake.ack.iter())
            .chain(handshake.refusal.iter())
            .chain(protocol.messages().iter().flat_map(Message::types))
            .chain(properties);
        let role_name = DeclarationBuilder::to_role_name(role);

        for declaration in schema.types() {
            let Some(origin) = &declaration.origin else {
                continue;
            };
            let name = typedef_schema::Import::strip_alias(&declaration.name);

            if name.to_pascal_name() == role_name
                && imports.find_namespace(&origin.schema) == Some(namespace)
            {
                return Err(format!(
                    "the imported type `{namespace}.{role_name}` conflicts with the generated role namespace"
                ));
            }
        }

        let namespace = format!("{namespace}.{role_name}");
        let mut names = CsNameTable::for_schema(
            schema,
            &namespace,
            true,
            !plan.layout.requirements().patterns().is_empty(),
            payloads,
        )?;

        let members = [
            ("Definition", true),
            ("Binding", true),
            ("OpenOperations", handshake.open.is_some()),
            ("AckOperations", handshake.ack.is_some()),
            ("RefusalOperations", handshake.refusal.is_some()),
        ];

        for (member, present) in members {
            if present
                && (protocol.name.to_pascal_name() == member
                    || protocol
                        .messages()
                        .iter()
                        .any(|message| message.name.to_pascal_name() == member))
            {
                return Err(format!(
                    "`{member}` conflicts with a generated protocol member"
                ));
            }
        }

        names.insert(protocol.name.to_pascal_name())?;
        names.insert(Symbol::Channel(peer).to_pascal())?;
        if protocol
            .messages()
            .iter()
            .any(|message| message.receiver == role)
            || (role == Role::Provider && protocol.handshake.is_declared())
        {
            names.insert(Symbol::Router(peer).to_pascal())?;
        }

        for message in protocol.messages() {
            names.insert(message.name.to_pascal_name())?;
            names.insert(message.name.to_codec_class_name())?;
        }

        Ok(())
    }
}
