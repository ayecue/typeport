use crate::{Bundle, Encoding, SendContext, SendSession, Urgency};

#[test]
fn should_resolve_pending_send_with_bundle_override_and_ordinary_urgency() {
    let mut context = SendContext {
        session: None,
        message: 7,
        since: 2,
        validates: true,
        declared_limit: 512,
        frame_limit: 1024,
        default_bundle: Bundle::Common,
        bundle: Some(Bundle::Key(9)),
        urgency: Urgency::Prompt,
    };

    let overridden = context.describe_default();

    assert_eq!(overridden.message, 7);
    assert_eq!(overridden.encoding, Encoding::Pending);
    assert_eq!(overridden.bundle, Bundle::Key(9));
    assert_eq!(overridden.urgency, Urgency::Ordinary);
    assert_eq!(overridden.frame_limit, 1024);
    assert_eq!(overridden.body_limit, 512);

    context.bundle = None;
    context.declared_limit = 0;

    let default_bundle = context.describe_default();

    assert_eq!(default_bundle.bundle, Bundle::Common);
    assert_eq!(default_bundle.body_limit, 0);
}

#[test]
fn should_resolve_active_send_encoding_and_validation_limit() {
    let session = SendSession {
        connection: 3,
        generation: 4,
        major: 1,
        minor: 2,
        native: true,
    };
    let mut context = SendContext {
        session: Some(session),
        message: u32::MAX,
        since: 0,
        validates: false,
        declared_limit: 128,
        frame_limit: usize::MAX,
        default_bundle: Bundle::Common,
        bundle: None,
        urgency: Urgency::Prompt,
    };

    let native = context.describe_default();

    assert_eq!(native.encoding, Encoding::Native);
    assert_eq!(native.urgency, Urgency::Prompt);
    assert_eq!(native.body_limit, usize::MAX);
    assert_eq!(native.message, u32::MAX);
    assert_eq!(native.frame_limit, usize::MAX);

    context.session = Some(SendSession {
        native: false,
        ..session
    });
    context.validates = true;
    context.declared_limit = 77;

    let converted = context.describe_default();

    assert_eq!(converted.encoding, Encoding::Convert);
    assert_eq!(converted.body_limit, 77);
}
