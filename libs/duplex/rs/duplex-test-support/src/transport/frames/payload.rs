use super::reader::Reader;
use super::slice::LAST_FRAME;
use super::{Slice, Version};

const DEPRECATION_FLAG: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Message {
        type_id: u32,
        id: Option<u32>,
        body: Vec<u8>,
    },
    ResponseEnd {
        id: u32,
        body: Vec<u8>,
    },
    Failure {
        id: u32,
        code: u32,
        body: Vec<u8>,
    },
    Listen,
    Open {
        id: u32,
        core: Version,
        protocol: Version,
        fingerprint: u32,
        payload: Vec<u8>,
    },
    Ack {
        id: u32,
        connection: u32,
        core: Version,
        protocol: Version,
        fingerprint: u32,
        deprecation: Option<String>,
        payload: Vec<u8>,
    },
    Refuse {
        id: u32,
        reason: u32,
        core: Version,
        protocol: Version,
        majors: Vec<u16>,
        payload: Vec<u8>,
    },
    Ping,
    Pong,
    Close {
        reason: u32,
    },
    Cancel {
        id: u32,
    },
    ResponseStart {
        id: u32,
        body: Vec<u8>,
    },
    ResponseItem {
        id: u32,
        body: Vec<u8>,
    },
    ResponseItems {
        id: u32,
        count: u16,
        body: Vec<u8>,
    },
    ResponseCredit {
        id: u32,
        count: u32,
    },
    MessageItem {
        id: u32,
        body: Vec<u8>,
    },
    MessageItems {
        id: u32,
        count: u16,
        body: Vec<u8>,
    },
    MessageEnd {
        id: u32,
        body: Vec<u8>,
    },
    MessageCredit {
        id: u32,
        count: u32,
    },
    Fragment {
        is_last: bool,
        bytes: Vec<u8>,
    },
    Unknown {
        kind: u8,
        payload: Vec<u8>,
    },
}

impl Frame {
    pub(super) fn decode_all(bytes: &[u8]) -> Vec<Self> {
        let mut reader = Reader { bytes, position: 0 };
        let mut frames = Vec::new();

        while reader.position < bytes.len() {
            let kind = reader.read_byte();
            let length = if kind & LAST_FRAME == 0 {
                reader.read_varuint_length()
            } else {
                bytes.len() - reader.position
            };
            let payload = &bytes[reader.position..reader.position + length];

            reader.position += length;
            frames.push(Self::decode(kind & !LAST_FRAME, payload));
        }

        frames
    }

    fn decode(kind: u8, payload: &[u8]) -> Self {
        let mut reader = Reader {
            bytes: payload,
            position: 0,
        };

        match kind {
            0 => {
                let key = reader.read_varuint_u32();
                let id = (key & 1 == 1).then(|| reader.read_varuint_u32());

                Self::Message {
                    type_id: key >> 1,
                    id,
                    body: reader.read_tail().to_vec(),
                }
            }
            1 => Self::ResponseEnd {
                id: reader.read_varuint_u32(),
                body: reader.read_tail().to_vec(),
            },
            2 => Self::Failure {
                id: reader.read_varuint_u32(),
                code: reader.read_varuint_u32(),
                body: reader.read_tail().to_vec(),
            },
            4 => Self::Listen,
            5 => {
                let id = reader.read_fixed32();
                let fingerprint = reader.read_fixed32();

                Self::Open {
                    id,
                    core: reader.read_version(),
                    protocol: reader.read_version(),
                    fingerprint,
                    payload: reader.read_tail().to_vec(),
                }
            }
            6 => {
                let has_deprecation = reader.read_byte() & DEPRECATION_FLAG != 0;
                let id = reader.read_fixed32();
                let connection = reader.read_fixed32();
                let fingerprint = reader.read_fixed32();

                Self::Ack {
                    id,
                    connection,
                    core: reader.read_version(),
                    protocol: reader.read_version(),
                    fingerprint,
                    deprecation: has_deprecation.then(|| reader.read_text()),
                    payload: reader.read_tail().to_vec(),
                }
            }
            7 => Self::Refuse {
                id: reader.read_fixed32(),
                reason: reader.read_varuint_u32(),
                core: reader.read_version(),
                protocol: reader.read_version(),
                majors: (0..reader.read_varuint())
                    .map(|_| reader.read_varuint_u16())
                    .collect(),
                payload: reader.read_tail().to_vec(),
            },
            8 => Self::Ping,
            9 => Self::Pong,
            10 => Self::Close {
                reason: u32::from(reader.read_byte()) + 1,
            },
            3 => Self::Cancel {
                id: reader.read_varuint_u32(),
            },
            11 => Self::ResponseStart {
                id: reader.read_varuint_u32(),
                body: reader.read_tail().to_vec(),
            },
            12 => Self::ResponseItem {
                id: reader.read_varuint_u32(),
                body: reader.read_tail().to_vec(),
            },
            13 => Self::ResponseCredit {
                id: reader.read_varuint_u32(),
                count: reader.read_varuint_u32(),
            },
            14 => Self::MessageItem {
                id: reader.read_varuint_u32(),
                body: reader.read_tail().to_vec(),
            },
            15 => Self::MessageEnd {
                id: reader.read_varuint_u32(),
                body: reader.read_tail().to_vec(),
            },
            16 => Self::MessageCredit {
                id: reader.read_varuint_u32(),
                count: reader.read_varuint_u32(),
            },
            17 => Self::Fragment {
                is_last: reader.read_byte() == 1,
                bytes: reader.read_tail().to_vec(),
            },
            18 => Self::ResponseItems {
                id: reader.read_varuint_u32(),
                count: u16::from_le_bytes([reader.read_byte(), reader.read_byte()]),
                body: reader.read_tail().to_vec(),
            },
            19 => Self::MessageItems {
                id: reader.read_varuint_u32(),
                count: u16::from_le_bytes([reader.read_byte(), reader.read_byte()]),
                body: reader.read_tail().to_vec(),
            },
            _ => Self::Unknown {
                kind,
                payload: payload.to_vec(),
            },
        }
    }

    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let (kind, payload) = self.encode();
        let mut bytes = vec![kind];

        Slice::write_varuint(&mut bytes, payload.len() as u64);
        bytes.extend_from_slice(&payload);

        bytes
    }

    pub(super) fn encode(&self) -> (u8, Vec<u8>) {
        let mut payload = Vec::new();
        let kind = match self {
            Self::Message { type_id, id, body } => {
                let key = (type_id << 1) | u32::from(id.is_some());

                Slice::write_varuint(&mut payload, u64::from(key));
                if let Some(id) = id {
                    Slice::write_varuint(&mut payload, u64::from(*id));
                }

                payload.extend_from_slice(body);

                0
            }
            Self::ResponseEnd { id, body } => Self::write_body(&mut payload, *id, body, 1),
            Self::Failure { id, code, body } => {
                Slice::write_varuint(&mut payload, u64::from(*id));
                Slice::write_varuint(&mut payload, u64::from(*code));
                payload.extend_from_slice(body);

                2
            }
            Self::Cancel { id } => {
                Slice::write_varuint(&mut payload, u64::from(*id));

                3
            }
            Self::ResponseStart { id, body } => Self::write_body(&mut payload, *id, body, 11),
            Self::ResponseItem { id, body } => Self::write_body(&mut payload, *id, body, 12),
            Self::ResponseItems { id, count, body } => {
                Slice::write_varuint(&mut payload, u64::from(*id));
                payload.extend_from_slice(&count.to_le_bytes());
                payload.extend_from_slice(body);

                18
            }
            Self::ResponseCredit { id, count } => Self::write_count(&mut payload, *id, *count, 13),
            Self::MessageItem { id, body } => Self::write_body(&mut payload, *id, body, 14),
            Self::MessageItems { id, count, body } => {
                Slice::write_varuint(&mut payload, u64::from(*id));
                payload.extend_from_slice(&count.to_le_bytes());
                payload.extend_from_slice(body);

                19
            }
            Self::MessageEnd { id, body } => Self::write_body(&mut payload, *id, body, 15),
            Self::MessageCredit { id, count } => Self::write_count(&mut payload, *id, *count, 16),
            Self::Listen => 4,
            Self::Open {
                id,
                core,
                protocol,
                fingerprint,
                payload: declared_payload,
            } => {
                payload.extend_from_slice(&id.to_le_bytes());
                payload.extend_from_slice(&fingerprint.to_le_bytes());
                core.encode(&mut payload);
                protocol.encode(&mut payload);
                payload.extend_from_slice(declared_payload);

                5
            }
            Self::Ack {
                id,
                connection,
                core,
                protocol,
                fingerprint,
                deprecation,
                payload: declared_payload,
            } => {
                payload.push(if deprecation.is_some() {
                    DEPRECATION_FLAG
                } else {
                    0
                });
                payload.extend_from_slice(&id.to_le_bytes());
                payload.extend_from_slice(&connection.to_le_bytes());
                payload.extend_from_slice(&fingerprint.to_le_bytes());
                core.encode(&mut payload);
                protocol.encode(&mut payload);
                if let Some(note) = deprecation {
                    Slice::write_varuint(&mut payload, note.len() as u64);
                    payload.extend_from_slice(note.as_bytes());
                }

                payload.extend_from_slice(declared_payload);

                6
            }
            Self::Refuse {
                id,
                reason,
                core,
                protocol,
                majors,
                payload: declared_payload,
            } => {
                payload.extend_from_slice(&id.to_le_bytes());
                Slice::write_varuint(&mut payload, u64::from(*reason));
                core.encode(&mut payload);
                protocol.encode(&mut payload);
                Slice::write_varuint(&mut payload, majors.len() as u64);
                for major in majors {
                    Slice::write_varuint(&mut payload, u64::from(*major));
                }

                payload.extend_from_slice(declared_payload);

                7
            }
            Self::Ping => 8,
            Self::Pong => 9,
            Self::Close { reason } => {
                payload.push(u8::try_from(reason.saturating_sub(1)).unwrap_or(u8::MAX));

                10
            }
            Self::Fragment { is_last, bytes } => {
                payload.push(u8::from(*is_last));
                payload.extend_from_slice(bytes);

                17
            }
            Self::Unknown {
                kind,
                payload: unknown_payload,
            } => {
                payload.extend_from_slice(unknown_payload);

                *kind
            }
        };

        (kind, payload)
    }

    fn write_body(payload: &mut Vec<u8>, id: u32, body: &[u8], kind: u8) -> u8 {
        Slice::write_varuint(payload, u64::from(id));
        payload.extend_from_slice(body);

        kind
    }

    fn write_count(payload: &mut Vec<u8>, id: u32, count: u32, kind: u8) -> u8 {
        Slice::write_varuint(payload, u64::from(id));
        Slice::write_varuint(payload, u64::from(count));

        kind
    }
}
