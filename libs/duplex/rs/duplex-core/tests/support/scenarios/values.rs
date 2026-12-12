use std::collections::BTreeMap;

use duplex_core::{ErrorCode, Message, Protocol, Requirement, Role, VersionInfo, Violation};
use duplex_test_support::fixtures::calculator_client::{Add, Count, Divide, Log, Reset, Sum};
use duplex_test_support::fixtures::calculator_provider::{
    Calculation, Confirm, DivisionFailure, Phase, Progress, Quotient,
};
use duplex_test_support::fixtures::login_client::{Credentials, Whoami};
use duplex_test_support::fixtures::login_provider::{Denial, Login, Session};
use duplex_test_support::fixtures::vault_client::Reveal;
use duplex_test_support::fixtures::vault_provider::Vault;
use duplex_test_support::fixtures::{calculator_client, login_client};
use duplex_test_support::frames::{self, Frame, Slice, Version};
use serde_json::{Value, json};
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::Encode;

const DECLARED_FAILURE: u32 = 0;
const CORE: Version = Version { major: 1, minor: 0 };

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Calculator,
    Login,
    Vault,
}

impl Subject {
    pub fn from_scenario(scenario: &Value) -> Result<Self> {
        match scenario.get("protocol").and_then(Value::as_str) {
            None | Some("calculator") => Ok(Self::Calculator),
            Some("login") => Ok(Self::Login),
            Some("vault") => Ok(Self::Vault),
            Some(other) => Err(format!("no protocol `{other}`")),
        }
    }

    fn channel_id(self) -> u32 {
        match self {
            Self::Calculator => <Calculation as Protocol>::CHANNEL_ID,
            Self::Login => <Login as Protocol>::CHANNEL_ID,
            Self::Vault => <Vault as Protocol>::CHANNEL_ID,
        }
    }

    fn version(self) -> Version {
        let version = match self {
            Self::Calculator => <Calculation as Protocol>::VERSION,
            Self::Login => <Login as Protocol>::VERSION,
            Self::Vault => <Vault as Protocol>::VERSION,
        };

        Version {
            major: version.major,
            minor: version.minor,
        }
    }

    fn versions(self) -> &'static [VersionInfo] {
        match self {
            Self::Calculator => <Calculation as Protocol>::VERSIONS,
            Self::Login => <Login as Protocol>::VERSIONS,
            Self::Vault => <Vault as Protocol>::VERSIONS,
        }
    }

    fn type_id(self, name: &str) -> Result<u32> {
        match (self, name) {
            (Self::Calculator, name) => CalculatorMessage::id(name),
            (Self::Login, "Whoami") => Ok(<Whoami as Message>::ID),
            (Self::Vault, "Reveal") => Ok(<Reveal as Message>::ID),
            (_, name) => Err(format!("no message `{name}`")),
        }
    }

    fn encode_body(self, name: &str, fields: &Value, minor: u16) -> Result<Vec<u8>> {
        match (self, name) {
            (Self::Calculator, name) => {
                CalculatorMessage::from_name(name, fields)?.encode_body(minor)
            }
            (Self::Login, "Whoami") => encode_bytes(&Whoami {}, minor),
            (Self::Vault, "Reveal") => encode_bytes(
                &Reveal {
                    name: parse_text(fields, "name")?.into(),
                },
                minor,
            ),
            (_, name) => Err(format!("no message `{name}`")),
        }
    }

    fn encode_reply(self, name: &str, value: &Value, minor: u16) -> Result<Vec<u8>> {
        match (self, name) {
            (Self::Calculator, name) => encode_reply(name, value, minor),
            (Self::Login, "Whoami") => {
                encode_bytes(&value.as_str().ok_or("no name")?.to_owned(), minor)
            }
            (Self::Vault, "Reveal") => {
                encode_bytes(&value.as_str().ok_or("no secret")?.to_owned(), minor)
            }
            (_, name) => Err(format!("`{name}` is no request")),
        }
    }

    fn encode_failure(self, name: &str, value: &Value, minor: u16) -> Result<Vec<u8>> {
        match self {
            Self::Calculator => encode_failure(name, value, minor),
            Self::Login | Self::Vault => Err(format!("no failure of `{name}`")),
        }
    }

    fn encode_payload(self, frame: &str, fields: &Value) -> Result<Vec<u8>> {
        if let Some(raw) = fields.get("payloadBytes") {
            return decode_hex(raw.as_str().ok_or("no hex")?);
        }

        let Some(payload) = fields.get("payload") else {
            return Ok(Vec::new());
        };

        match (self, frame) {
            (Self::Login, "Open") => encode_bytes(
                &Self::parse_credentials(payload)?,
                BinaryWriter::NEWEST_MINOR,
            ),
            (Self::Login, "Ack") => encode_bytes(
                &Session {
                    greeting: parse_text(payload, "greeting")?,
                },
                BinaryWriter::NEWEST_MINOR,
            ),
            (Self::Login, "Refuse") => {
                encode_bytes(&Self::parse_denial(payload)?, BinaryWriter::NEWEST_MINOR)
            }
            _ => Err(format!(
                "the {self:?} protocol carries nothing in `{frame}`"
            )),
        }
    }

    pub fn parse_credentials(value: &Value) -> Result<Credentials> {
        Ok(Credentials {
            user: parse_text(value, "user")?,
            token: parse_text(value, "token")?,
        })
    }

    pub fn parse_denial(value: &Value) -> Result<Denial> {
        match value.as_str() {
            Some("UnknownUser") => Ok(Denial::UnknownUser),
            Some("WrongToken") => Ok(Denial::WrongToken),
            _ => Err(format!("no denial {value}")),
        }
    }

    pub fn to_denial_json(denial: login_client::Denial) -> Value {
        json!(format!("{denial:?}"))
    }
}

const PHASES: [(&str, Phase); 3] = [
    ("Pending", Phase::Pending),
    ("Active", Phase::Active),
    ("Final", Phase::Final),
];

fn encode_bytes<T: Encode<Binary> + ?Sized>(value: &T, minor: u16) -> Result<Vec<u8>> {
    let mut writer = BinaryWriter::new();

    writer.set_minor(minor);
    value
        .encode(&mut writer)
        .map_err(|error| error.to_string())?;

    Ok(writer.into_bytes())
}

pub fn parse_entry(value: &Value) -> Result<(&str, &Value)> {
    match value.as_object() {
        Some(object) if object.len() == 1 => {
            let (key, value) = object
                .iter()
                .next()
                .expect("the one-entry object yields its entry");

            Ok((key.as_str(), value))
        }
        _ => Err(format!("not one entry: {value}")),
    }
}

pub fn parse_number(value: &Value, key: &str) -> Result<i64> {
    value[key]
        .as_i64()
        .ok_or_else(|| format!("no integer `{key}` in {value}"))
}

pub fn parse_id(value: &Value, key: &str) -> Result<u32> {
    u32::try_from(parse_number(value, key)?).map_err(|error| error.to_string())
}

fn parse_text(value: &Value, key: &str) -> Result<String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("no text `{key}` in {value}"))
}

pub fn decode_hex(text: &str) -> Result<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(text.get(index..index + 2).unwrap_or(""), 16)
                .map_err(|error| error.to_string())
        })
        .collect()
}

pub fn parse_error_code(value: &Value) -> Result<ErrorCode> {
    let name = value.as_str().ok_or_else(|| format!("no code: {value}"))?;

    (1..=u32::from(u8::MAX))
        .filter_map(|number| ErrorCode::try_from(number).ok())
        .find(|code| format!("{code:?}") == name)
        .ok_or_else(|| format!("no error code `{name}`"))
}

pub fn parse_role(value: &Value) -> Result<Role> {
    match value.as_str() {
        Some("client") => Ok(Role::Client),
        Some("provider") => Ok(Role::Provider),
        _ => Err(format!("no role: {value}")),
    }
}

pub enum CalculatorMessage {
    Log(Log<'static>),
    Add(Add),
    Divide(Divide),
    Reset(Reset),
    Confirm(Confirm<'static>),
    Progress(Progress<'static>),
    Count(Count),
    Sum(Sum),
}

impl CalculatorMessage {
    pub fn from_value(value: &Value) -> Result<Self> {
        let (name, fields) = parse_entry(value)?;

        Self::from_name(name, fields)
    }

    fn from_name(name: &str, fields: &Value) -> Result<Self> {
        Ok(match name {
            "Log" => Self::Log(Log {
                text: parse_text(fields, "text")?.into(),
            }),
            "Add" => Self::Add(Add {
                a: parse_number(fields, "a")?,
                b: parse_number(fields, "b")?,
            }),
            "Divide" => Self::Divide(Divide {
                dividend: parse_number(fields, "dividend")?,
                divisor: parse_number(fields, "divisor")?,
                precision: fields
                    .get("precision")
                    .map(|precision| {
                        precision
                            .as_u64()
                            .and_then(|precision| u8::try_from(precision).ok())
                            .ok_or_else(|| format!("{precision} is no precision"))
                    })
                    .transpose()?,
            }),
            "Reset" => Self::Reset(Reset {}),
            "Count" => Self::Count(Count {
                to: u32::try_from(parse_number(fields, "to")?)
                    .map_err(|error| error.to_string())?,
            }),
            "Sum" => Self::Sum(Sum {}),
            "Confirm" => Self::Confirm(Confirm {
                question: parse_text(fields, "question")?.into(),
            }),
            "Progress" => Self::Progress(Progress {
                phase: parse_phase(&fields["phase"])?,
                done_share: None,
                steps: Vec::new().into(),
                counts: BTreeMap::new(),
                note: None,
                eta: fields.get("eta").and_then(Value::as_f64),
            }),
            _ => return Err(format!("no message `{name}`")),
        })
    }

    pub fn to_progress_json(progress: &calculator_client::Progress<'_>) -> Value {
        let mut fields = json!({ "phase": to_phase_json(progress.phase) });

        if let Some(eta) = progress.eta {
            fields["eta"] = json!(eta);
        }

        json!({ "Progress": fields })
    }

    pub fn id(name: &str) -> Result<u32> {
        Ok(match name {
            "Log" => <Log<'static> as Message>::ID,
            "Add" => <Add as Message>::ID,
            "Divide" => <Divide as Message>::ID,
            "Reset" => <Reset as Message>::ID,
            "Confirm" => <Confirm<'static> as Message>::ID,
            "Progress" => <Progress<'static> as Message>::ID,
            "Count" => <Count as Message>::ID,
            "Sum" => <Sum as Message>::ID,
            _ => return Err(format!("no message `{name}`")),
        })
    }

    fn encode_body(&self, minor: u16) -> Result<Vec<u8>> {
        match self {
            Self::Log(log) => encode_bytes(log, minor),
            Self::Add(add) => encode_bytes(add, minor),
            Self::Divide(divide) => encode_bytes(divide, minor),
            Self::Reset(reset) => encode_bytes(reset, minor),
            Self::Confirm(confirm) => encode_bytes(confirm, minor),
            Self::Progress(progress) => encode_bytes(progress, minor),
            Self::Count(count) => encode_bytes(count, minor),
            Self::Sum(sum) => encode_bytes(sum, minor),
        }
    }
}

pub fn to_quotient_json(quotient: &calculator_client::Quotient) -> Value {
    match quotient {
        calculator_client::Quotient::Exact { value } => json!({ "Exact": { "value": value } }),
        calculator_client::Quotient::WithRemainder { value, remainder } => {
            json!({ "WithRemainder": { "value": value, "remainder": remainder } })
        }
    }
}

pub fn to_phase_json(phase: calculator_client::Phase) -> Value {
    json!(match phase {
        calculator_client::Phase::Pending => "Pending",
        calculator_client::Phase::Active => "Active",
        calculator_client::Phase::Final => "Final",
    })
}

fn parse_phase(value: &Value) -> Result<Phase> {
    PHASES
        .iter()
        .find(|(name, _)| value.as_str() == Some(name))
        .map(|(_, phase)| *phase)
        .ok_or_else(|| format!("no phase {value}"))
}

fn parse_quotient(value: &Value) -> Result<Quotient> {
    let (name, fields) = parse_entry(value)?;

    match name {
        "Exact" => Ok(Quotient::Exact {
            value: parse_number(fields, "value")?,
        }),
        "WithRemainder" => Ok(Quotient::WithRemainder {
            value: parse_number(fields, "value")?,
            remainder: parse_number(fields, "remainder")?,
        }),
        _ => Err(format!("no quotient `{name}`")),
    }
}

fn encode_reply(message: &str, value: &Value, minor: u16) -> Result<Vec<u8>> {
    match message {
        "Add" | "Sum" => encode_bytes(&value.as_i64().ok_or("no sum")?, minor),
        "Divide" => encode_bytes(&parse_quotient(value)?, minor),
        "Confirm" => encode_bytes(&value.as_bool().ok_or("no confirmation")?, minor),
        "Count" => encode_bytes(&value.as_u64().ok_or("no sum")?, minor),
        _ => Err(format!("`{message}` has no response")),
    }
}

fn encode_segment(kind: &str, message: &str, value: &Value, minor: u16) -> Result<Vec<u8>> {
    match (kind, message) {
        ("ResponseStart", "Count") => encode_bytes(&parse_phase(value)?, minor),
        ("ResponseItem", "Count") => {
            let item = value.as_u64().and_then(|item| u32::try_from(item).ok());

            encode_bytes(&item.ok_or("no number")?, minor)
        }
        ("MessageItem", "Sum") => encode_bytes(&value.as_i64().ok_or("no term")?, minor),
        _ => Err(format!("no `{kind}` of `{message}`")),
    }
}

fn encode_failure(message: &str, value: &Value, minor: u16) -> Result<Vec<u8>> {
    match (message, value.as_str()) {
        ("Divide", Some("ByZero")) => encode_bytes(&DivisionFailure::ByZero, minor),
        ("Divide", Some("Refusal")) => encode_bytes(&DivisionFailure::Refusal, minor),
        _ => Err(format!("no failure of `{message}`: {value}")),
    }
}

fn create_frame(value: &Value, minor: u16, subject: Subject) -> Result<Frame> {
    let (kind, fields) = parse_entry(value)?;

    Ok(match kind {
        "Message" => {
            let id = fields
                .get("id")
                .map(|_| parse_id(fields, "id"))
                .transpose()?;

            if let Some(body) = fields["body"].as_str() {
                let name = fields["message"].as_str().ok_or("no message")?;

                Frame::Message {
                    type_id: subject.type_id(name)?,
                    id,
                    body: decode_hex(body)?,
                }
            } else {
                let (name, message) = find_message(fields)?;

                Frame::Message {
                    type_id: subject.type_id(name)?,
                    id,
                    body: subject.encode_body(name, message, minor)?,
                }
            }
        }
        "ResponseEnd" => {
            let (name, value) = find_message(fields)?;

            Frame::ResponseEnd {
                id: parse_id(fields, "id")?,
                body: subject.encode_reply(name, value, minor)?,
            }
        }
        "ResponseStart" | "ResponseItem" | "MessageItem" | "MessageEnd" => {
            let id = parse_id(fields, "id")?;
            let body = match (fields["body"].as_str(), find_message(fields)) {
                (Some(body), _) => decode_hex(body)?,
                (None, Ok((name, value))) => encode_segment(kind, name, value, minor)?,
                (None, Err(_)) => Vec::new(),
            };

            match kind {
                "ResponseStart" => Frame::ResponseStart { id, body },
                "ResponseItem" => Frame::ResponseItem { id, body },
                "MessageItem" => Frame::MessageItem { id, body },
                _ => Frame::MessageEnd { id, body },
            }
        }
        "ResponseCredit" => Frame::ResponseCredit {
            id: parse_id(fields, "id")?,
            count: parse_id(fields, "count")?,
        },
        "MessageCredit" => Frame::MessageCredit {
            id: parse_id(fields, "id")?,
            count: parse_id(fields, "count")?,
        },
        "Cancel" => Frame::Cancel {
            id: parse_id(fields, "id")?,
        },
        "Fragment" => {
            let encoded_frame = create_frame(&fields["of"], minor, subject)?.to_bytes();
            let index = |name: &str, default: usize| -> Result<usize> {
                fields.get(name).map_or(Ok(default), |index| {
                    index
                        .as_u64()
                        .and_then(|index| usize::try_from(index).ok())
                        .filter(|&index| index <= encoded_frame.len())
                        .ok_or_else(|| {
                            format!("no index `{name}` in {} bytes", encoded_frame.len())
                        })
                })
            };
            let (start, end) = (index("from", 0)?, index("to", encoded_frame.len())?);

            Frame::Fragment {
                is_last: end == encoded_frame.len(),
                bytes: encoded_frame[start..end].to_vec(),
            }
        }
        "Failure" => {
            let id = parse_id(fields, "id")?;

            if let Some(reason) = fields.get("rejected") {
                Frame::Failure {
                    id,
                    code: u32::from(parse_error_code(reason)?),
                    body: match fields.get("violation") {
                        Some(violation) => encode_bytes(&parse_violation(violation)?, minor)?,
                        None => Vec::new(),
                    },
                }
            } else {
                let (name, value) = find_message(fields)?;

                Frame::Failure {
                    id,
                    code: DECLARED_FAILURE,
                    body: subject.encode_failure(name, value, minor)?,
                }
            }
        }
        "Listen" => Frame::Listen,
        "Ping" => Frame::Ping,
        "Pong" => Frame::Pong,
        "Open" => {
            let protocol = parse_version(fields, "protocol", subject.version())?;

            Frame::Open {
                id: parse_id(fields, "id")?,
                core: parse_version(fields, "core", CORE)?,
                protocol,
                fingerprint: resolve_fingerprint(fields, protocol, subject)?,
                payload: subject.encode_payload(kind, fields)?,
            }
        }
        "Ack" => {
            let protocol = parse_version(fields, "protocol", subject.version())?;

            Frame::Ack {
                id: parse_id(fields, "id")?,
                connection: parse_id(fields, "connection")?,
                core: parse_version(fields, "core", CORE)?,
                protocol,
                fingerprint: resolve_fingerprint(fields, protocol, subject)?,
                deprecation: fields["deprecation"].as_str().map(str::to_owned),
                payload: subject.encode_payload(kind, fields)?,
            }
        }
        "Refuse" => Frame::Refuse {
            id: parse_id(fields, "id")?,
            reason: u32::from(parse_error_code(&fields["reason"])?),
            core: parse_version(fields, "core", CORE)?,
            protocol: parse_version(fields, "protocol", subject.version())?,
            majors: match fields.get("majors") {
                Some(majors) => majors
                    .as_array()
                    .ok_or("majors are a list")?
                    .iter()
                    .map(|major| {
                        major
                            .as_u64()
                            .and_then(|major| u16::try_from(major).ok())
                            .ok_or_else(|| format!("{major} is no major"))
                    })
                    .collect::<Result<_>>()?,
                None => vec![subject.version().major],
            },
            payload: subject.encode_payload(kind, fields)?,
        },
        "Close" => Frame::Close {
            reason: u32::from(parse_error_code(&fields["reason"])?),
        },
        "Unknown" => Frame::Unknown {
            kind: u8::try_from(parse_number(fields, "kind")?).map_err(|error| error.to_string())?,
            payload: decode_hex(&parse_text(fields, "payload")?)?,
        },
        _ => return Err(format!("no frame `{kind}`")),
    })
}

fn parse_version(fields: &Value, key: &str, default: Version) -> Result<Version> {
    let Some(version) = fields.get(key) else {
        return Ok(default);
    };
    let text = version
        .as_str()
        .ok_or_else(|| format!("{key} is a version"))?;
    let (major, minor) = text
        .split_once('.')
        .ok_or_else(|| format!("`{text}` is no version"))?;
    let segment = |segment: &str| {
        segment
            .parse()
            .map_err(|_| format!("`{text}` is no version"))
    };

    Ok(Version {
        major: segment(major)?,
        minor: segment(minor)?,
    })
}

fn resolve_fingerprint(fields: &Value, version: Version, subject: Subject) -> Result<u32> {
    if fields.get("fingerprint").is_some() {
        return parse_id(fields, "fingerprint");
    }

    Ok(subject
        .versions()
        .get(usize::from(version.minor))
        .filter(|_| version.major == subject.version().major)
        .map_or(0, |version| version.fingerprint))
}

fn find_message(fields: &Value) -> Result<(&str, &Value)> {
    fields
        .as_object()
        .and_then(|object| object.iter().find(|(key, _)| key.as_str() != "id"))
        .map(|(key, value)| (key.as_str(), value))
        .ok_or_else(|| format!("no message in {fields}"))
}

pub fn encode_batch(value: &Value, from: Role, subject: Subject) -> Result<Vec<u8>> {
    if let Some(raw) = value.get("bytes") {
        return decode_hex(raw.as_str().ok_or("no hex")?);
    }

    let minor = match value.get("minor") {
        Some(minor) => {
            u16::try_from(minor.as_u64().ok_or("no minor")?).map_err(|error| error.to_string())?
        }
        None => BinaryWriter::NEWEST_MINOR,
    };
    let frames = value["frames"]
        .as_array()
        .ok_or("no frames")?
        .iter()
        .map(|value| create_frame(value, minor, subject))
        .collect::<Result<_>>()?;
    let from = match value.get("from") {
        Some(from) => parse_role(from)?,
        None => from,
    };
    let batch = Slice {
        core: match value.get("core") {
            Some(core) => {
                u8::try_from(core.as_u64().ok_or("no core")?).map_err(|error| error.to_string())?
            }
            None => frames::CORE,
        },
        channel: match value.get("channel") {
            Some(_) => parse_id(value, "channel")?,
            None => subject.channel_id(),
        },
        sender: u8::try_from(u32::from(from)).map_err(|error| error.to_string())?,
        connection: parse_id(value, "connection")?,
        frames,
    };
    let mut bytes = batch.encode();

    if let Some(cut) = value.get("truncate") {
        let cut =
            usize::try_from(cut.as_u64().ok_or("no length")?).map_err(|error| error.to_string())?;

        bytes.truncate(bytes.len().saturating_sub(cut));
    }

    Ok(bytes)
}

fn parse_violation(value: &Value) -> Result<Violation> {
    let path = value["path"]
        .as_array()
        .ok_or("a violation has a path")?
        .iter()
        .map(|position| {
            position
                .as_u64()
                .and_then(|position| u32::try_from(position).ok())
                .ok_or_else(|| format!("{position} is no position"))
        })
        .collect::<Result<_>>()?;
    let requirement = match value["requirement"].as_str() {
        Some("MinLength") => Requirement::MinLength,
        Some("MaxLength") => Requirement::MaxLength,
        Some("Minimum") => Requirement::Minimum,
        Some("Maximum") => Requirement::Maximum,
        Some("Pattern") => Requirement::Pattern,
        Some("Limit") => Requirement::Limit,
        other => return Err(format!("{other:?} is no requirement")),
    };

    Ok(Violation { path, requirement })
}
