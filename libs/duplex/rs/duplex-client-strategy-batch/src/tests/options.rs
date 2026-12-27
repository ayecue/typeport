use duplex_strategy::{Bundle, SendContext, SendSession, Urgency};

use crate::Options;

#[test]
fn should_use_default_bundle_when_no_bundle_is_selected() {
    for (default_bundle, expected) in [
        (Bundle::Common, Bundle::Common),
        (Bundle::Key(0), Bundle::Key(0)),
        (Bundle::Key(u32::MAX), Bundle::Key(u32::MAX)),
    ] {
        let context = SendContext {
            session: None,
            message: 0,
            since: 0,
            validates: false,
            declared_limit: 0,
            frame_limit: 0,
            default_bundle,
            bundle: None,
            urgency: Urgency::Ordinary,
        };

        assert_eq!(Options::resolve(&context).bundle, expected);
    }
}

#[test]
fn should_override_default_bundle_with_selected_key_bundle() {
    let context = SendContext {
        session: None,
        message: 0,
        since: 0,
        validates: true,
        declared_limit: usize::MAX,
        frame_limit: usize::MAX,
        default_bundle: Bundle::Key(7),
        bundle: Some(Bundle::Key(8)),
        urgency: Urgency::Prompt,
    };

    assert_eq!(Options::resolve(&context).bundle, Bundle::Key(8));

    let common_override = SendContext {
        default_bundle: Bundle::Key(7),
        bundle: Some(Bundle::Common),
        ..context
    };

    assert_eq!(Options::resolve(&common_override).bundle, Bundle::Common);
}

#[test]
fn should_keep_prompt_urgency_only_when_a_session_exists() {
    let target = SendSession {
        connection: 3,
        generation: 9,
        major: 1,
        minor: 0,
        native: true,
    };
    let mut context = SendContext {
        session: None,
        message: 0,
        since: 0,
        validates: true,
        declared_limit: 100,
        frame_limit: 200,
        default_bundle: Bundle::Common,
        bundle: None,
        urgency: Urgency::Prompt,
    };

    assert_eq!(Options::resolve(&context).urgency, Urgency::Ordinary);

    for session in [
        target,
        SendSession {
            native: false,
            major: 0,
            ..target
        },
    ] {
        context.session = Some(session);
        assert_eq!(Options::resolve(&context).urgency, Urgency::Prompt);
    }

    context.urgency = Urgency::Ordinary;
    assert_eq!(Options::resolve(&context).urgency, Urgency::Ordinary);
    context.session = None;
    assert_eq!(Options::resolve(&context).urgency, Urgency::Ordinary);
}
