#[path = "support/policy.rs"]
mod support;

use duplex_strategy::{Bundle, Encoding, SendContext, SendSession, Urgency};

use self::support::{ClientPeer, EmptyClientPeer};
use crate::{Options, Policy};

#[test]
fn should_resolve_bundle_override_and_session_urgency() {
    let mut context = SendContext {
        session: None,
        message: 1,
        since: 1,
        validates: true,
        declared_limit: 512,
        frame_limit: 1024,
        default_bundle: Bundle::Common,
        bundle: Some(Bundle::Key(7)),
        urgency: Urgency::Prompt,
    };

    let pending = Options::resolve(&context);

    assert_eq!(pending.bundle, Bundle::Key(7));
    assert_eq!(pending.urgency, Urgency::Ordinary);

    context.session = Some(SendSession {
        connection: 1,
        generation: 1,
        major: 2,
        minor: 3,
        native: true,
    });
    context.bundle = None;
    context.default_bundle = Bundle::Key(4);

    let active = Options::resolve(&context);

    assert_eq!(active.bundle, Bundle::Key(4));
    assert_eq!(active.urgency, Urgency::Prompt);
}

#[test]
fn should_describe_pending_and_native_client_sends_with_limits() {
    let mut context = SendContext {
        session: None,
        message: 1,
        since: 3,
        validates: true,
        declared_limit: 512,
        frame_limit: 1024,
        default_bundle: Bundle::Common,
        bundle: Some(Bundle::Key(9)),
        urgency: Urgency::Prompt,
    };

    let pending = Policy::describe::<ClientPeer>(context).expect("pending send described");

    assert_eq!(pending.encoding, Encoding::Pending);
    assert_eq!(pending.bundle, Bundle::Key(9));
    assert_eq!(pending.urgency, Urgency::Ordinary);
    assert_eq!(pending.body_limit, 512);
    assert_eq!(pending.frame_limit, 1024);

    context.session = Some(SendSession {
        connection: 2,
        generation: 5,
        major: 2,
        minor: 3,
        native: true,
    });
    context.bundle = None;

    let native = Policy::describe::<ClientPeer>(context).expect("native send described");

    assert_eq!(native.encoding, Encoding::Native);
    assert_eq!(native.urgency, Urgency::Prompt);
    assert_eq!(native.bundle, Bundle::Common);

    context.validates = false;
    context.declared_limit = 0;
    assert_eq!(
        Policy::describe::<ClientPeer>(context)
            .expect("unvalidated send described")
            .body_limit,
        usize::MAX
    );
}

#[test]
fn should_reject_out_of_table_messages_and_unsupported_client_sessions() {
    let session = SendSession {
        connection: 2,
        generation: 5,
        major: 2,
        minor: 3,
        native: true,
    };
    let mut context = SendContext {
        session: Some(session),
        message: 1,
        since: 3,
        validates: true,
        declared_limit: 512,
        frame_limit: 1024,
        default_bundle: Bundle::Common,
        bundle: None,
        urgency: Urgency::Ordinary,
    };

    assert!(Policy::describe::<ClientPeer>(context).is_some());
    context.message = 2;
    assert!(Policy::describe::<ClientPeer>(context).is_none());
    context.message = u32::MAX;
    assert!(Policy::describe::<ClientPeer>(context).is_none());
    context.message = 1;

    for unsupported in [
        SendSession {
            minor: 2,
            ..session
        },
        SendSession {
            native: false,
            ..session
        },
        SendSession {
            major: 1,
            native: false,
            minor: 0,
            ..session
        },
        SendSession {
            major: 3,
            ..session
        },
    ] {
        context.session = Some(unsupported);
        assert!(Policy::describe::<ClientPeer>(context).is_none());
    }

    context.session = Some(session);
    context.since = 4;
    assert!(Policy::describe::<ClientPeer>(context).is_none());
    context.since = 3;
    assert!(Policy::describe::<ClientPeer>(context).is_some());
}

#[test]
fn should_allow_unlisted_message_ids_for_handwritten_peers() {
    let context = SendContext {
        session: Some(SendSession {
            connection: 2,
            generation: 5,
            major: 2,
            minor: 3,
            native: true,
        }),
        message: 99,
        since: 3,
        validates: true,
        declared_limit: 300,
        frame_limit: 1024,
        default_bundle: Bundle::Common,
        bundle: None,
        urgency: Urgency::Prompt,
    };

    let description = Policy::describe::<EmptyClientPeer>(context)
        .expect("handwritten peer omits catalog bounds");

    assert_eq!(description.message, 99);
    assert_eq!(description.encoding, Encoding::Native);
    assert_eq!(description.body_limit, 300);
}
