use duplex_provider_strategy::{Catalog, Peer, ProviderSide};
use duplex_strategy::{SendContext, SendDescription};

use crate::Options;
use crate::pending::PendingPolicy;

pub struct Policy;

impl Policy {
    pub fn describe<P: Peer<Side = ProviderSide>>(context: SendContext) -> Option<SendDescription> {
        // Check the local catalog before mapping the ID to an earlier protocol version.
        if !P::SEND_REQUIREMENTS.is_empty()
            && context.message as usize >= P::SEND_REQUIREMENTS.len()
        {
            return None;
        }

        let encoding = PendingPolicy::encoding::<P>(&context)?;
        let options = Options::resolve(&context);

        Some(SendDescription {
            message: context.message,
            encoding,
            bundle: options.bundle,
            urgency: options.urgency,
            frame_limit: context.frame_limit,
            body_limit: Catalog::<P>::resolve_limit(context.validates, context.declared_limit),
        })
    }
}

#[cfg(test)]
mod tests {
    use duplex_core::{
        Capabilities, ClientSide, MessageRequirementTable, Peer, Protocol, ProviderSide,
        SecurityLevel, TransportFlavour, Version, VersionInfo,
    };
    use duplex_strategy::{Bundle, Encoding, SendContext, SendSession, Urgency};

    use super::Policy;

    struct DemoProtocol;
    impl Protocol for DemoProtocol {
        type Ack = ();
        type Open = ();
        type Refusal = ();

        const CHANNEL: &'static str = "demo";
        const CHANNEL_ID: u32 = 1;
        const FLAVOURS: &'static [TransportFlavour] = &[];
        const HANDSHAKE: bool = false;
        const REQUIRES: Capabilities = Capabilities::NONE;
        const SECURITY: SecurityLevel = SecurityLevel::None;
        const SIGNED: bool = false;
        const VERSION: Version = Version { major: 2, minor: 3 };
        const VERSIONS: &'static [VersionInfo] = &[];
    }

    struct DemoClient;
    struct DemoProvider;

    impl Peer for DemoClient {
        type Protocol = DemoProtocol;
        type Remote = DemoProvider;
        type Side = ClientSide;
    }

    impl Peer for DemoProvider {
        type Protocol = DemoProtocol;
        type Remote = DemoClient;
        type Side = ProviderSide;

        const SEND_REQUIREMENTS: &'static [&'static MessageRequirementTable] =
            &[&MessageRequirementTable::NONE; 2];
    }

    #[test]
    fn should_describe_declared_provider_messages_and_reject_unknown_ids() {
        let context = SendContext {
            session: Some(SendSession {
                connection: 1,
                generation: 1,
                major: 2,
                minor: 3,
                native: true,
            }),
            message: 1,
            since: 1,
            validates: true,
            declared_limit: 512,
            frame_limit: 1024,
            default_bundle: Bundle::Common,
            bundle: Some(Bundle::Key(3)),
            urgency: Urgency::Prompt,
        };
        let described = Policy::describe::<DemoProvider>(context).expect("valid message");

        assert_eq!(described.message, 1);
        assert_eq!(described.encoding, Encoding::Native);
        assert_eq!(described.urgency, Urgency::Prompt);
        assert_eq!(described.bundle, Bundle::Key(3));
        assert_eq!(described.frame_limit, 1024);
        assert_eq!(described.body_limit, usize::MAX);

        let unknown = SendContext {
            message: 2,
            ..context
        };

        assert_eq!(Policy::describe::<DemoProvider>(unknown), None);

        let unavailable_minor = SendContext {
            since: 4,
            ..context
        };

        assert_eq!(Policy::describe::<DemoProvider>(unavailable_minor), None);

        let pending = SendContext {
            session: None,
            ..context
        };

        assert_eq!(
            Policy::describe::<DemoProvider>(pending).unwrap().encoding,
            Encoding::Pending
        );
    }
}
