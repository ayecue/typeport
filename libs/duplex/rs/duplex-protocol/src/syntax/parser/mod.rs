mod protocol;

use protocol::ProtocolParser;
use typedef_schema::{
    DefinitionError, ExtensionPlace, SchemaLibrary, SchemaParser, TokenKind, Version,
};

use crate::model::{CoreUse, Definition, Message, Protocol, Status};

pub(super) const USE: &str = "use";
pub(super) const CORE: &str = "core";
pub(super) const DEPRECATED_KEYWORD: &str = "deprecated";
pub(super) const UNSUPPORTED_KEYWORD: &str = "unsupported";
pub(super) const OPEN: &str = "open";
pub(super) const ACK: &str = "ack";
pub(super) const REFUSE: &str = "refuse";
pub(super) const PROTOCOL: &str = "protocol";
pub(super) const MESSAGE: &str = "message";
pub(crate) const RESULT: &str = "Result";
pub(crate) const STREAM: &str = "Stream";
pub(super) const PLACEHOLDER: &str = "_";
pub(super) const SECURITY: &str = "security";
pub(super) const SIGNED_KEYWORD: &str = "signed";
pub(super) const FLAVOUR: &str = "flavour";
pub(super) const HEALTH_CHECK: &str = "health_check";
pub(super) const STREAM_WINDOW: &str = "stream_window";
pub(super) const TIMEOUT: &str = "timeout";
pub(super) const SNAPSHOT: &str = "snapshot";
pub(super) const BY: &str = "by";
pub(super) const MAX_MESSAGE: &str = "max_message";
pub(super) const LIMIT: &str = "limit";
pub(super) const OFF: &str = "off";
pub(super) const INTERVAL: &str = "interval";
pub(super) const UNHEALTHY_THRESHOLD: &str = "unhealthy_threshold";
pub(super) const CLOSE_THRESHOLD: &str = "close_threshold";

const EXTENSION_PLACES: &[ExtensionPlace] = &[Protocol::TAG_PLACE, Message::TAG_PLACE];

pub(crate) struct DefinitionParser {
    parser: SchemaParser,
}

impl DefinitionParser {
    pub(crate) fn new(source: &str) -> Result<Self, DefinitionError> {
        Ok(Self {
            parser: SchemaParser::new(source, EXTENSION_PLACES)?,
        })
    }

    pub(crate) fn parse(
        mut self,
        library: &mut SchemaLibrary,
    ) -> Result<Definition, DefinitionError> {
        let core = self.parse_uses()?;
        let version_statuses = self.parse_version_statuses()?;
        let mut protocol: Option<Protocol> = None;

        loop {
            let docs = self.parser.parse_docs();
            let tags = self.parser.parse_tags()?;
            let token = self.parser.peek().clone();

            match &token.kind {
                TokenKind::End if docs.is_empty() && tags.is_empty() => {
                    self.parser.link_imports(library)?;

                    let schema = self.parser.into_schema();

                    return Ok(Definition {
                        core,
                        status: Status::Current,
                        version_statuses,
                        protocol,
                        schema,
                    });
                }
                TokenKind::Ident(keyword) if keyword == PROTOCOL => {
                    self.parser.advance();
                    if protocol.is_some() {
                        return Err(DefinitionError::new(
                            token.span,
                            "a definition can declare only one protocol",
                        ));
                    }

                    protocol = Some(
                        ProtocolParser::new(&mut self.parser)
                            .parse_protocol(docs, tags, token.span)?,
                    );
                }
                _ => {
                    if !self.parser.parse_item(docs, tags)? {
                        return Err(self.parser.create_token_error(
                            "`protocol`, `const`, `tag`, `struct`, `union` or `enum`",
                        ));
                    }
                }
            }
        }
    }

    fn parse_uses(&mut self) -> Result<Option<CoreUse>, DefinitionError> {
        let mut core = None;

        while self.parser.is_keyword(USE) {
            if !self.is_core_use() {
                self.parser.parse_use()?;
                continue;
            }

            let span = self.parser.peek().span;

            self.parser.advance();
            self.parser.advance();

            let version = self.parser.parse_version()?;

            self.parser.expect(';')?;
            if core.is_some() {
                return Err(DefinitionError::new(
                    span,
                    "`use core` can appear only once",
                ));
            }

            core = Some(CoreUse { version, span });
        }

        Ok(core)
    }

    fn is_core_use(&self) -> bool {
        matches!(&self.parser.peek_next().kind, TokenKind::Ident(name) if name == CORE)
    }

    fn parse_version_statuses(&mut self) -> Result<Vec<(Version, Status)>, DefinitionError> {
        let mut version_statuses: Vec<(Version, Status)> = Vec::new();

        loop {
            let span = self.parser.peek().span;
            let is_deprecation = if self.parser.consume_keyword(DEPRECATED_KEYWORD) {
                true
            } else if self.parser.consume_keyword(UNSUPPORTED_KEYWORD) {
                false
            } else {
                return Ok(version_statuses);
            };
            let version = self.parser.parse_version()?;
            let status = if is_deprecation {
                Status::Deprecation(self.parser.parse_text()?)
            } else {
                Status::Unavailable
            };

            self.parser.expect(';')?;
            if version_statuses
                .iter()
                .any(|(status_version, _)| *status_version == version)
            {
                return Err(DefinitionError::new(
                    span,
                    format!("the status of {version} is declared more than once"),
                ));
            }

            version_statuses.push((version, status));
        }
    }
}
