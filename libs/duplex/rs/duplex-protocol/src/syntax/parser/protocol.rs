use typedef_schema::{
    DefinitionError, DocumentationRef, Field, SchemaParser, Span, TagList, TokenKind, TypeRef,
};

use super::{
    ACK, BY, CLOSE_THRESHOLD, FLAVOUR, HEALTH_CHECK, INTERVAL, LIMIT, MAX_MESSAGE, MESSAGE, OFF,
    OPEN, PLACEHOLDER, REFUSE, RESULT, SECURITY, SIGNED_KEYWORD, SNAPSHOT, STREAM, STREAM_WINDOW,
    TIMEOUT, UNHEALTHY_THRESHOLD,
};
use crate::model::{
    Flavour, Handshake, HealthCheckSetting, Message, Peer, Protocol, Response, ResponseBody, Role,
    Security, SecurityLevel, Stream, StreamField,
};

pub(super) struct ProtocolParser<'p> {
    parser: &'p mut SchemaParser,
}

impl<'p> ProtocolParser<'p> {
    pub(super) fn new(parser: &'p mut SchemaParser) -> Self {
        Self { parser }
    }

    pub(super) fn parse_protocol(
        &mut self,
        docs: DocumentationRef,
        tags: TagList,
        span: Span,
    ) -> Result<Protocol, DefinitionError> {
        let name = self.parser.parse_name()?;

        self.parser.expect('=')?;

        let channel = self.parser.parse_text()?;

        self.parser.expect('{')?;

        let mut peers: [Option<Peer>; 2] = [None, None];
        let mut handshake = Handshake::default();
        let mut flavours = Vec::new();
        let mut security = None;
        let mut limit = None;
        let mut messages = Vec::new();

        while !self.parser.consume('}') {
            let docs = self.parser.parse_docs();
            let token = self.parser.peek().clone();

            if self.parser.consume_keyword(FLAVOUR) {
                flavours.push(self.parse_flavour(token.span)?);
                continue;
            }

            if self.parser.consume_keyword(SECURITY) {
                if security.is_some() {
                    return Err(DefinitionError::new(
                        token.span,
                        "the protocol declares `security` more than once",
                    ));
                }

                security = Some(self.parse_security()?);
                continue;
            }

            if self.parser.consume_keyword(LIMIT) {
                if limit.is_some() {
                    return Err(DefinitionError::new(
                        token.span,
                        "the protocol declares `limit` more than once",
                    ));
                }

                limit = Some(self.parser.parse_size()?);
                self.parser.expect(';')?;
                continue;
            }

            if let Some(slot) = self.find_handshake_slot(&mut handshake) {
                if !docs.is_empty() {
                    return Err(DefinitionError::new(
                        token.span,
                        "a handshake payload can't have a doc comment; document its type instead",
                    ));
                }

                if slot.is_some() {
                    let keyword = match &token.kind {
                        TokenKind::Ident(keyword) => keyword.as_str(),
                        _ => "",
                    };

                    return Err(DefinitionError::new(
                        token.span,
                        format!("the protocol declares more than one `{keyword}` payload"),
                    ));
                }

                self.parser.advance();
                *slot = Some(self.parser.parse_type_ref()?);
                self.parser.expect(';')?;
                continue;
            }

            let role = match &token.kind {
                TokenKind::Ident(keyword) => Role::from_keyword(keyword),
                _ => None,
            };
            let Some(role) = role else {
                return Err(self.parser.create_token_error(
                    "`client`, `provider`, `open`, `ack`, `refuse`, `flavour`, `security`, `limit` or `}`",
                ));
            };

            self.parser.advance();

            let slot = &mut peers[usize::from(role.id())];

            if slot.is_some() {
                return Err(DefinitionError::new(
                    token.span,
                    format!("the protocol has more than one {}", role.keyword()),
                ));
            }

            let name = self.parser.parse_name()?;

            *slot = Some(Peer {
                docs,
                name,
                role,
                span: token.span,
            });
            self.parser.expect('{')?;

            let mut id = 0;

            while !self.parser.consume('}') {
                messages.push(self.parse_message(id, role)?);
                id += 1;
            }
        }

        let [Some(client), Some(provider)] = peers else {
            return Err(DefinitionError::new(
                span,
                "the protocol needs both a client and a provider",
            ));
        };

        Ok(Protocol {
            docs,
            tags,
            name,
            channel,
            handshake,
            flavours,
            security,
            limit,
            peers: [client, provider],
            messages,
            span,
        })
    }

    fn parse_security(&mut self) -> Result<Security, DefinitionError> {
        let span = self.parser.peek().span;
        let keyword = self.parser.parse_name()?;
        let level = SecurityLevel::ALL
            .into_iter()
            .find(|level| level.keyword() == keyword)
            .ok_or_else(|| {
                DefinitionError::new(
                    span,
                    format!(
                        "`{keyword}` isn't a security level; use `encrypted` or `authenticated`"
                    ),
                )
            })?;
        let has_signature = self.parser.consume_keyword(SIGNED_KEYWORD);

        self.parser.expect(';')?;

        Ok(Security {
            level,
            is_signed: has_signature,
        })
    }

    fn parse_flavour(&mut self, span: Span) -> Result<Flavour, DefinitionError> {
        let transport = self.parser.parse_name()?;

        self.parser.expect('{')?;

        let mut health_check = None;
        let mut stream_window = None;
        let mut timeout = None;
        let mut max_message = None;

        while !self.parser.consume('}') {
            let setting = self.parser.peek().span;
            let name = self.parser.parse_name()?;
            let duplicate = match name.as_str() {
                HEALTH_CHECK => health_check.is_some(),
                STREAM_WINDOW => stream_window.is_some(),
                TIMEOUT => timeout.is_some(),
                MAX_MESSAGE => max_message.is_some(),
                _ => {
                    return Err(DefinitionError::new(
                        setting,
                        format!(
                            "`{name}` isn't a flavour setting; use `{HEALTH_CHECK}`, `{STREAM_WINDOW}`, `{TIMEOUT}` or `{MAX_MESSAGE}`"
                        ),
                    ));
                }
            };

            if duplicate {
                return Err(DefinitionError::new(
                    setting,
                    format!("the flavour sets `{name}` more than once"),
                ));
            }

            self.parser.expect('=')?;
            match name.as_str() {
                HEALTH_CHECK => health_check = Some(self.parse_health_check()?),
                STREAM_WINDOW => {
                    let window = self.parser.parse_number()?;

                    if window == 0 {
                        return Err(DefinitionError::new(
                            setting,
                            "a stream window must be at least 1",
                        ));
                    }

                    stream_window = Some(window);
                }
                TIMEOUT => timeout = Some(self.parse_duration()?),
                _ => max_message = Some(self.parser.parse_size()?),
            }

            self.parser.expect(';')?;
        }

        Ok(Flavour {
            transport,
            health_check,
            stream_window,
            timeout,
            max_message,
            span,
        })
    }

    fn parse_health_check(&mut self) -> Result<HealthCheckSetting, DefinitionError> {
        if self.parser.consume_keyword(OFF) {
            return Ok(HealthCheckSetting::Off);
        }

        self.parser.expect('{')?;

        let (mut interval, mut unhealthy_threshold, mut close_threshold) = (None, None, None);

        while !self.parser.consume('}') {
            let span = self.parser.peek().span;
            let name = self.parser.parse_name()?;
            let slot = match name.as_str() {
                INTERVAL => &mut interval,
                UNHEALTHY_THRESHOLD => &mut unhealthy_threshold,
                CLOSE_THRESHOLD => &mut close_threshold,
                _ => {
                    return Err(DefinitionError::new(
                        span,
                        format!(
                            "`{name}` isn't a health check setting; use `{INTERVAL}`, `{UNHEALTHY_THRESHOLD}` or `{CLOSE_THRESHOLD}`"
                        ),
                    ));
                }
            };

            if slot.is_some() {
                return Err(DefinitionError::new(
                    span,
                    format!("the health check sets `{name}` more than once"),
                ));
            }

            self.parser.expect('=')?;
            *slot = Some(if name == INTERVAL {
                self.parse_duration()?
            } else {
                self.parser.parse_number()?
            });
            if !self.parser.consume(',') {
                self.parser.expect('}')?;
                break;
            }
        }

        Ok(HealthCheckSetting::On {
            interval,
            unhealthy_threshold,
            close_threshold,
        })
    }

    fn find_handshake_slot<'h>(
        &self,
        handshake: &'h mut Handshake,
    ) -> Option<&'h mut Option<TypeRef>> {
        let TokenKind::Ident(keyword) = &self.parser.peek().kind else {
            return None;
        };

        match keyword.as_str() {
            OPEN => Some(&mut handshake.open),
            ACK => Some(&mut handshake.ack),
            REFUSE => Some(&mut handshake.refusal),
            _ => None,
        }
    }

    fn parse_message(&mut self, id: u32, receiver: Role) -> Result<Message, DefinitionError> {
        let docs = self.parser.parse_docs();
        let tags = self.parser.parse_tags()?;
        let token = self.parser.peek().clone();

        if !self.parser.consume_keyword(MESSAGE) {
            return Err(self.parser.create_token_error("`message` or `}`"));
        }

        let name = self.parser.parse_name()?;
        let (fields, stream) = self.parse_message_fields()?;
        let response = if self.parser.peek().kind == TokenKind::Arrow {
            self.parser.advance();

            Some(self.parse_response()?)
        } else {
            None
        };

        if stream.is_some() && response.is_none() {
            return Err(DefinitionError::new(
                token.span,
                format!(
                    "`{name}` has a stream, so it must declare a response: the result its receiver reports"
                ),
            ));
        }

        let (mut timeout, mut limit) = (None, None);
        let mut snapshot_key = None;

        loop {
            let span = self.parser.peek().span;

            if self.parser.consume_keyword(TIMEOUT) {
                if response.is_none() {
                    return Err(DefinitionError::new(
                        span,
                        format!("`{name}` is a notification, so it has no response to time out"),
                    ));
                }

                if timeout.replace(self.parse_duration()?).is_some() {
                    return Err(DefinitionError::new(
                        span,
                        format!("`{name}` declares more than one timeout"),
                    ));
                }
            } else if self.parser.consume_keyword(SNAPSHOT) {
                if snapshot_key.is_some() {
                    return Err(DefinitionError::new(
                        span,
                        format!("`{name}` declares more than one snapshot key"),
                    ));
                }

                if !self.parser.consume_keyword(BY) {
                    return Err(self.parser.create_token_error("`by`"));
                }

                let key = self.parser.parse_name()?;
                let field = fields
                    .iter()
                    .find(|field| field.name == key)
                    .ok_or_else(|| {
                        DefinitionError::new(
                            span,
                            format!("unknown snapshot key `{key}` on `{name}`"),
                        )
                    })?;

                snapshot_key = Some(field.order);
            } else if self.parser.consume_keyword(LIMIT) {
                if limit.replace(self.parser.parse_size()?).is_some() {
                    return Err(DefinitionError::new(
                        span,
                        format!("`{name}` declares more than one limit"),
                    ));
                }
            } else {
                break;
            }
        }

        Ok(Message {
            docs,
            tags,
            name,
            previous_name: None,
            id,
            receiver,
            fields,
            stream,
            response,
            snapshot_key,
            timeout,
            limit,
            span: token.span,
        })
    }

    fn parse_message_fields(
        &mut self,
    ) -> Result<(Vec<Field>, Option<StreamField>), DefinitionError> {
        let mut stream = None;
        let fields = self.parser.parse_field_list(|parser, head| {
            if stream.is_some() {
                return Err(DefinitionError::new(
                    head.span,
                    "a stream must be the message's last field",
                ));
            }

            if !parser.is_keyword(STREAM) {
                return Ok(Some(head));
            }

            if head.optional || head.flatten {
                return Err(DefinitionError::new(
                    head.span,
                    "a stream can't be optional or flattened",
                ));
            }

            if !head.tags.is_empty() {
                return Err(DefinitionError::new(head.span, "a stream can't have tags"));
            }

            let stream_span = parser.peek().span;
            let field_stream = ProtocolParser::new(parser).parse_stream()?;

            if field_stream.start.is_some() {
                return Err(DefinitionError::new(
                    stream_span,
                    "a message's stream can't declare a start value; the message's other fields serve as its start",
                ));
            }

            stream = Some(StreamField {
                docs: head.docs,
                name: head.name,
                stream: field_stream,
                span: head.span,
            });

            Ok(None)
        })?;

        Ok((fields, stream))
    }

    fn parse_response(&mut self) -> Result<Response, DefinitionError> {
        if !self.parser.consume_keyword(RESULT) {
            return Ok(Response {
                body: self.parse_response_body()?,
                failure: None,
            });
        }

        self.parser.expect('<')?;

        let body = self.parse_response_body()?;

        self.parser.expect(',')?;

        let failure = self.parser.parse_type_ref()?;

        self.parser.expect('>')?;

        Ok(Response {
            body,
            failure: Some(failure),
        })
    }

    fn parse_response_body(&mut self) -> Result<ResponseBody, DefinitionError> {
        if self.parser.is_keyword(STREAM) {
            return Ok(ResponseBody::Stream(self.parse_stream()?));
        }

        Ok(ResponseBody::Value(self.parser.parse_type_ref()?))
    }

    fn parse_stream(&mut self) -> Result<Stream, DefinitionError> {
        if !self.parser.consume_keyword(STREAM) {
            return Err(self.parser.create_token_error("`Stream`"));
        }

        let (start, end) = if self.parser.consume('(') {
            let start = self.parse_stream_boundary()?;

            self.parser.expect(',')?;

            let end = self.parse_stream_boundary()?;

            self.parser.expect(')')?;

            (start, end)
        } else {
            (None, None)
        };
        let item = self.parser.parse_type_argument()?;
        let items = self
            .parser
            .parse_length_requirement(SchemaParser::parse_count_bound)?;

        Ok(Stream {
            start,
            end,
            item,
            items,
        })
    }

    fn parse_stream_boundary(&mut self) -> Result<Option<TypeRef>, DefinitionError> {
        if self.parser.consume_keyword(PLACEHOLDER) {
            return Ok(None);
        }

        self.parser.parse_type_ref().map(Some)
    }

    fn parse_duration(&mut self) -> Result<u32, DefinitionError> {
        self.parser.parse_number_with_unit(
            &[("ms", 1), ("s", 1_000), ("m", 60_000)],
            "a duration",
            1,
        )
    }
}
