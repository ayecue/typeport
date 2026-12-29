use typedef_schema::{DefinitionError, SchemaCheck, TypeDeclaration, TypeKind, TypeRef};

use super::ConstraintTable;
use crate::model::{Message, Protocol, ResponseBody, Role};

impl ConstraintTable<'_> {
    pub(super) fn verify_limit(
        &self,
        protocol: &Protocol,
        message: &Message,
    ) -> Result<(), DefinitionError> {
        let name = &message.name;

        if message.receiver == Role::Client && message.response.is_none() && message.limit.is_some()
        {
            return Err(DefinitionError::new(
                message.span,
                format!(
                    "`{name}` is a notification of the provider and cannot declare a `limit`; limits apply only to messages the client sends"
                ),
            ));
        }

        if let Some(stream) = &message.stream {
            SchemaCheck::verify_length(stream.stream.items, stream.span)?;
        }

        let limit = u64::from(protocol.limit_for(message));

        for (description, size) in self.collect_client_frames(message) {
            if size > limit {
                return Err(DefinitionError::new(
                    message.span,
                    format!(
                        "{description} of `{name}` has a maximum encoded size of {size} bytes, more than its limit of {limit}; increase the `limit` of `{name}`"
                    ),
                ));
            }
        }

        Ok(())
    }

    fn collect_client_frames(&self, message: &Message) -> Vec<(&'static str, u64)> {
        let mut frames = Vec::new();

        if message.receiver == Role::Provider {
            frames.push((
                "the message",
                self.definition.compute_bounded_size(&message.fields),
            ));
            if let Some(field) = &message.stream {
                frames.push((
                    "an item of the stream",
                    self.compute_upper_bound(&field.stream.item),
                ));
                frames.extend(
                    field
                        .stream
                        .end
                        .iter()
                        .map(|end| ("the end of the stream", self.compute_upper_bound(end))),
                );
            }

            return frames;
        }

        let Some(response) = &message.response else {
            return frames;
        };

        match &response.body {
            ResponseBody::Value(ty) => frames.push(("the response", self.compute_upper_bound(ty))),
            ResponseBody::Stream(stream) => {
                frames.push((
                    "an item of the response",
                    self.compute_upper_bound(&stream.item),
                ));
                frames.extend(
                    stream.start.iter().map(|start| {
                        ("the start of the response", self.compute_upper_bound(start))
                    }),
                );
                frames.extend(
                    stream
                        .end
                        .iter()
                        .map(|end| ("the end of the response", self.compute_upper_bound(end))),
                );
            }
        }

        frames.extend(
            response
                .failure
                .iter()
                .map(|failure| ("the failure", self.compute_upper_bound(failure))),
        );

        frames
    }

    fn compute_upper_bound(&self, ty: &TypeRef) -> u64 {
        if let Some(size) = self.definition.compute_unspecialized_max_size(ty) {
            return size;
        }

        match ty {
            TypeRef::Declaration(name) => match self.definition.schema.find_declaration(name) {
                Some(
                    declaration @ TypeDeclaration {
                        kind: TypeKind::Struct { .. },
                        ..
                    },
                ) => self.definition.compute_bounded_struct_size(declaration),
                _ => 0,
            },
            _ => 0,
        }
    }
}
