use typedef_schema::{ComparisonMode, DefinitionError, Span, TypeComparison};

use super::ProtocolAdditionTable;
use crate::model::{Definition, Response, ResponseBody, Role, Stream};

pub(crate) struct ProtocolComparison<'a> {
    older_definition: &'a Definition,
    old_additions: &'a ProtocolAdditionTable,
    newer_definition: &'a Definition,
    types: TypeComparison<'a>,
    additions: ProtocolAdditionTable,
}

impl<'a> ProtocolComparison<'a> {
    pub(crate) fn resolve_additions(
        older_definition: &'a Definition,
        old_additions: &'a ProtocolAdditionTable,
        newer_definition: &'a Definition,
        minor: u16,
    ) -> Result<ProtocolAdditionTable, DefinitionError> {
        let mut comparison = Self {
            older_definition,
            old_additions,
            newer_definition,
            types: TypeComparison::new(
                &older_definition.schema,
                old_additions.types(),
                &newer_definition.schema,
                minor,
            )
            .with_exact_description(
                "a handshake payload, which peers read before they agree on a minor version",
            ),
            additions: ProtocolAdditionTable::default(),
        };

        comparison.types.compare_imports()?;
        comparison.compare()?;

        let Self {
            types,
            mut additions,
            ..
        } = comparison;

        additions.set_types(types.into_additions());

        Ok(additions)
    }

    fn compare(&mut self) -> Result<(), DefinitionError> {
        let (old_definition, new_definition) = (self.older_definition, self.newer_definition);

        if let (Some(old_core), Some(new_core)) = (old_definition.core, new_definition.core)
            && old_core.version.major != new_core.version.major
        {
            return Err(DefinitionError::new(
                new_core.span,
                format!(
                    "uses core {}, a different major than the previous version's core {}",
                    new_core.version, old_core.version
                ),
            ));
        }

        match (&old_definition.protocol, &new_definition.protocol) {
            (None, None) => {}
            (Some(old_protocol), Some(new_protocol)) => {
                if old_protocol.channel != new_protocol.channel {
                    return Err(DefinitionError::new(
                        new_protocol.span,
                        format!("changes the channel from {:?}", old_protocol.channel),
                    ));
                }

                let payloads = [
                    (
                        "open",
                        &old_protocol.handshake.open,
                        &new_protocol.handshake.open,
                    ),
                    (
                        "ack",
                        &old_protocol.handshake.ack,
                        &new_protocol.handshake.ack,
                    ),
                    (
                        "refuse",
                        &old_protocol.handshake.refusal,
                        &new_protocol.handshake.refusal,
                    ),
                ];

                for (keyword, old_payload, new_payload) in payloads {
                    match (old_payload, new_payload) {
                        (None, None) => {}
                        (Some(old_payload), Some(new_payload)) => {
                            let description = format!("the `{keyword}` payload");

                            self.types.compare_types(
                                old_payload,
                                new_payload,
                                ComparisonMode::Exact,
                                new_protocol.span,
                                &description,
                            )?;
                        }
                        _ => {
                            return Err(DefinitionError::new(
                                new_protocol.span,
                                format!("adds or removes the handshake's `{keyword}` payload"),
                            ));
                        }
                    }
                }

                for role in Role::ALL {
                    self.compare_messages(role)?;
                }
            }
            (_, new_protocol) => {
                let span = new_protocol
                    .as_ref()
                    .map_or_else(Span::default, |new_protocol| new_protocol.span);

                return Err(DefinitionError::new(span, "adds or removes the protocol"));
            }
        }

        self.types
            .compare_by_name(self.newer_definition.protocol.is_none())
    }

    fn compare_response(
        &mut self,
        old_response: &Response,
        new_response: &Response,
        span: Span,
        name: &str,
    ) -> Result<(), DefinitionError> {
        let description = format!("the response of `{name}`");

        match (&old_response.body, &new_response.body) {
            (ResponseBody::Value(old_value), ResponseBody::Value(new_value)) => {
                self.types.compare_types(
                    old_value,
                    new_value,
                    ComparisonMode::Append,
                    span,
                    &description,
                )?;
            }
            (ResponseBody::Stream(old_stream), ResponseBody::Stream(new_stream)) => {
                self.compare_stream(old_stream, new_stream, span, &description)?;
            }
            _ => {
                return Err(DefinitionError::new(
                    span,
                    format!("changes whether `{name}` streams its response"),
                ));
            }
        }

        match (&old_response.failure, &new_response.failure) {
            (None, None) => Ok(()),
            (Some(old_failure), Some(new_failure)) => {
                let description = format!("the failure of `{name}`");

                self.types.compare_types(
                    old_failure,
                    new_failure,
                    ComparisonMode::Append,
                    span,
                    &description,
                )
            }
            _ => Err(DefinitionError::new(
                span,
                format!("changes whether `{name}` declares a failure"),
            )),
        }
    }

    fn compare_stream(
        &mut self,
        old_stream: &Stream,
        new_stream: &Stream,
        span: Span,
        description: &str,
    ) -> Result<(), DefinitionError> {
        for (part, old_part, new_part) in [
            ("start", &old_stream.start, &new_stream.start),
            ("end", &old_stream.end, &new_stream.end),
        ] {
            match (old_part, new_part) {
                (None, None) => {}
                (Some(old_part), Some(new_part)) => {
                    self.types.compare_types(
                        old_part,
                        new_part,
                        ComparisonMode::Append,
                        span,
                        &format!("the {part} of {description}"),
                    )?;
                }
                _ => {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes whether {description} has a value at its {part}"),
                    ));
                }
            }
        }

        self.types.compare_types(
            &old_stream.item,
            &new_stream.item,
            ComparisonMode::Append,
            span,
            &format!("the items of {description}"),
        )
    }

    fn compare_messages(&mut self, role: Role) -> Result<(), DefinitionError> {
        let (old_definition, new_definition) = (self.older_definition, self.newer_definition);
        let (Some(old_protocol), Some(new_protocol)) =
            (&old_definition.protocol, &new_definition.protocol)
        else {
            return Ok(());
        };
        let old_messages: Vec<_> = old_protocol.collect_inbound_messages(role).collect();
        let new_messages: Vec<_> = new_protocol.collect_inbound_messages(role).collect();

        if let Some(removed_message) = old_messages.get(new_messages.len()) {
            return Err(DefinitionError::new(
                new_protocol.span,
                format!("removes the message `{}`", removed_message.name),
            ));
        }

        for (old_message, new_message) in old_messages.iter().zip(&new_messages) {
            let span = new_message.span;
            let name = &new_message.name;

            if old_message.snapshot_key != new_message.snapshot_key {
                return Err(DefinitionError::new(
                    span,
                    format!("changes the snapshot key of `{name}`"),
                ));
            }

            match (&old_message.stream, &new_message.stream) {
                (None, None) => {}
                (Some(old_stream_field), Some(new_stream_field)) => {
                    self.compare_stream(
                        &old_stream_field.stream,
                        &new_stream_field.stream,
                        span,
                        &format!("the stream of `{name}`"),
                    )?;
                }
                _ => {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes whether `{name}` streams"),
                    ));
                }
            }

            match (&old_message.response, &new_message.response) {
                (None, None) => {}
                (Some(old_response), Some(new_response)) => {
                    self.compare_response(old_response, new_response, span, name)?;
                }
                _ => {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes whether `{name}` has a response"),
                    ));
                }
            }

            self.types.compare_fields(
                &old_message.fields,
                &new_message.fields,
                ComparisonMode::Append,
                span,
            )?;

            let added_minor = self.old_additions.resolve_message_minor(old_message);

            self.additions
                .set_message(role, new_message.id, added_minor);
        }

        for added_message in new_messages.iter().skip(old_messages.len()) {
            self.additions
                .set_message(role, added_message.id, self.types.minor());
        }

        Ok(())
    }
}
