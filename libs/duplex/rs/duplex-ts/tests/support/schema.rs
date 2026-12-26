pub struct AliasFixture;

impl AliasFixture {
    const SOURCE: &str = r#"
use core 1.0;
use typedef 1.0;

const BODY: u8 = 17;
const DUPLEX_CORE_1_0: u8 = 18;
const PATTERN_0: u8 = 19;
const DUPLEX_TRANSPORT_1_0: u8 = 20;
const DUPLEX_CHANNEL_1_0: u8 = 21;

protocol Capabilities = "aliases" {
    open Tag;

    provider Provider {
        message Message {
            entry: Tag,
            counts: record<u32>,
        } -> ValueResponse
        message StreamExchange {
            items: Stream<u8>,
        } -> Stream<u8>
    }

    client Client {
        message DuplexMessage {}
    }
}

struct Tag { text: string(match "[a-z]+") }
enum BinaryReader { Entry }
enum BinaryWriter { Entry }
enum Pattern { Entry }
enum FieldMetadata { Entry }
enum MemberMetadata { Entry }
enum EncodeError { Entry }
enum EncodeFailure { Entry }
enum StreamResponse { Entry }
"#;

    pub fn create_source(members: &str) -> String {
        format!("{}enum ValueResponse {{ {members} }}", Self::SOURCE)
    }
}

pub struct PeerFixture;

impl PeerFixture {
    pub const SOURCE: &str = r#"
use core 1.0;

protocol PeerCheck = "peer-check" {
    provider Provider {
        message Ask {
            text: string,
        } -> string
    }

    client Client {
        message Notice {
            text: string,
        }
    }
}
"#;
}
