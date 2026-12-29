use typedef_schema::{
    DocumentationRef, ExtensionPlace, Field, Length, NumberKind, Span, TagList, TypeFingerprint,
    TypeRef,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Client,
    Provider,
}

impl Role {
    pub const ALL: [Self; 2] = [Self::Client, Self::Provider];

    #[must_use]
    pub fn id(self) -> u8 {
        match self {
            Self::Client => 0,
            Self::Provider => 1,
        }
    }

    #[must_use]
    pub fn remote_role(self) -> Self {
        match self {
            Self::Client => Self::Provider,
            Self::Provider => Self::Client,
        }
    }

    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Provider => "provider",
        }
    }

    #[must_use]
    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.keyword() == keyword)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Protocol {
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    pub channel: String,
    pub handshake: Handshake,
    pub flavours: Vec<Flavour>,
    pub security: Option<Security>,
    pub limit: Option<u32>,
    pub(crate) peers: [Peer; 2],
    pub(crate) messages: Vec<Message>,
    pub(crate) span: Span,
}

impl Protocol {
    pub const DEFAULT_LIMIT: u32 = 64 * 1024;
    pub const TAG_PLACE: ExtensionPlace = ExtensionPlace("protocol");

    #[must_use]
    pub fn limit_for(&self, message: &Message) -> u32 {
        message.limit.or(self.limit).unwrap_or(Self::DEFAULT_LIMIT)
    }

    #[must_use]
    pub fn find_peer(&self, role: Role) -> &Peer {
        &self.peers[usize::from(role.id())]
    }

    #[must_use]
    pub fn peers(&self) -> &[Peer; 2] {
        &self.peers
    }

    #[must_use]
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    #[must_use]
    pub fn has_snapshots(&self) -> bool {
        self.messages
            .iter()
            .any(|message| message.snapshot_key.is_some())
    }

    pub fn collect_inbound_messages(&self, role: Role) -> impl Iterator<Item = &Message> {
        self.messages
            .iter()
            .filter(move |message| message.receiver == role)
    }

    #[must_use]
    pub fn channel_id(&self) -> u32 {
        TypeFingerprint::hash_fnv1a(self.channel.as_bytes())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Security {
    pub level: SecurityLevel,
    pub is_signed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SecurityLevel {
    Encryption,
    Authentication,
}

impl SecurityLevel {
    pub const ALL: [Self; 2] = [Self::Encryption, Self::Authentication];

    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Encryption => "encrypted",
            Self::Authentication => "authenticated",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flavour {
    pub transport: String,
    pub health_check: Option<HealthCheckSetting>,
    pub stream_window: Option<u32>,
    pub timeout: Option<u32>,
    pub max_message: Option<u32>,
    pub(crate) span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthCheckSetting {
    Off,
    On {
        interval: Option<u32>,
        unhealthy_threshold: Option<u32>,
        close_threshold: Option<u32>,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Handshake {
    pub open: Option<TypeRef>,
    pub ack: Option<TypeRef>,
    pub refusal: Option<TypeRef>,
}

impl Handshake {
    #[must_use]
    pub fn is_declared(&self) -> bool {
        self.open.is_some() || self.ack.is_some() || self.refusal.is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Peer {
    pub docs: DocumentationRef,
    pub name: String,
    pub role: Role,
    pub(crate) span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    pub previous_name: Option<String>,
    pub id: u32,
    pub receiver: Role,
    pub fields: Vec<Field>,
    pub stream: Option<StreamField>,
    pub response: Option<Response>,
    pub(crate) snapshot_key: Option<u32>,
    pub timeout: Option<u32>,
    pub limit: Option<u32>,
    pub(crate) span: Span,
}

impl Message {
    pub const TAG_PLACE: ExtensionPlace = ExtensionPlace("message");

    #[must_use]
    pub fn snapshot_key(&self) -> Option<&Field> {
        let order = self.snapshot_key?;

        self.fields.iter().find(|field| field.order == order)
    }

    pub(crate) fn verify_snapshot(&self) -> Result<(), &'static str> {
        if self.snapshot_key.is_none() {
            return Ok(());
        }

        if self.response.is_some() || self.stream.is_some() {
            return Err("only a notification can declare a snapshot key");
        }

        let field = self.snapshot_key().ok_or("unknown snapshot key field")?;

        if field.optional
            || field.flatten
            || field.default.is_some()
            || !matches!(field.ty, TypeRef::Number(NumberKind::U32, _))
        {
            return Err("a snapshot key must be a required u32 field without a default");
        }

        Ok(())
    }

    #[must_use]
    pub fn sender(&self) -> Role {
        self.receiver.remote_role()
    }

    #[must_use]
    pub fn failure(&self) -> Option<&TypeRef> {
        self.response.as_ref()?.failure.as_ref()
    }

    pub fn types(&self) -> impl Iterator<Item = &TypeRef> {
        let stream = self.stream.iter().flat_map(|field| field.stream.types());
        let response = self.response.iter().flat_map(|response| {
            let body: Box<dyn Iterator<Item = &TypeRef>> = match &response.body {
                ResponseBody::Value(ty) => Box::new(std::iter::once(ty)),
                ResponseBody::Stream(stream) => Box::new(stream.types()),
            };

            body.chain(response.failure.iter())
        });

        self.fields
            .iter()
            .map(|field| &field.ty)
            .chain(stream)
            .chain(response)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamField {
    pub docs: DocumentationRef,
    pub name: String,
    pub stream: Stream,
    pub(crate) span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub body: ResponseBody,
    pub failure: Option<TypeRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResponseBody {
    Value(TypeRef),
    Stream(Stream),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub start: Option<TypeRef>,
    pub end: Option<TypeRef>,
    pub item: TypeRef,
    pub items: Length,
}

impl Stream {
    pub fn types(&self) -> impl Iterator<Item = &TypeRef> {
        self.start
            .iter()
            .chain(self.end.iter())
            .chain(std::iter::once(&self.item))
    }
}
