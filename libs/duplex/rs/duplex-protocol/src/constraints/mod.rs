mod failures;
mod limits;
mod names;
mod tags;

use std::collections::HashSet;

use typedef_schema::{DefinitionError, NameCase, NameTable, SchemaCheck};

use crate::model::Definition;

pub(crate) struct ConstraintTable<'a> {
    definition: &'a Definition,
    schema: SchemaCheck<'a>,
}

impl<'a> ConstraintTable<'a> {
    pub(crate) fn new(definition: &'a Definition) -> Self {
        Self {
            definition,
            schema: SchemaCheck::new(&definition.schema),
        }
    }

    pub(crate) fn verify(&self) -> Result<(), DefinitionError> {
        let mut names = NameTable::with_reserved_names(Self::RESERVED_NAMES);

        self.schema.verify_with(&mut names)?;
        self.verify_protocol_names(&mut names)?;

        if let Some(protocol) = &self.definition.protocol {
            if self.definition.core.is_none() {
                return Err(DefinitionError::new(
                    protocol.span,
                    "a protocol must declare the core version it builds on, such as `use core 1.0;`",
                ));
            }

            let mut transports = HashSet::new();

            for flavour in &protocol.flavours {
                if !NameCase::Snake.matches(&flavour.transport) {
                    return Err(DefinitionError::new(
                        flavour.span,
                        format!(
                            "the transport name `{}` must be snake_case",
                            flavour.transport
                        ),
                    ));
                }

                if !transports.insert(flavour.transport.as_str()) {
                    return Err(DefinitionError::new(
                        flavour.span,
                        format!("the flavour of `{}` is declared twice", flavour.transport),
                    ));
                }
            }

            self.verify_protocol_tags(protocol)?;

            let handshake = &protocol.handshake;

            for payload in [&handshake.open, &handshake.ack].into_iter().flatten() {
                self.schema.verify_type(payload, protocol.span)?;
            }

            if let Some(refusal) = &handshake.refusal {
                self.verify_declared_failure(refusal, protocol.span, "the refusal type")?;
            }

            for message in &protocol.messages {
                self.schema.verify_fields(&message.fields)?;
                message
                    .verify_snapshot()
                    .map_err(|reason| DefinitionError::new(message.span, reason))?;
                self.verify_limit(protocol, message)?;

                let failure = message.failure();

                for ty in message.types().skip(message.fields.len()) {
                    if Some(ty) != failure {
                        self.schema.verify_type(ty, message.span)?;
                    }
                }

                if let Some(failure) = failure {
                    self.verify_failure(failure, message.span)?;
                }
            }
        }

        Ok(())
    }
}
