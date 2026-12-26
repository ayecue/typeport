use duplex_client_strategy_batch::Policy;
use duplex_strategy::{Bundle, Encoding, SendContext, SendSession, Urgency};
use duplex_test_support::fixtures::tracking_client::Observer;

#[test]
fn should_recheck_minor_and_limits_when_client_work_is_admitted() {
    let mut context = SendContext {
        message: 2,
        since: 1,
        session: None,
        frame_limit: 96,
        validates: true,
        declared_limit: 48,
        default_bundle: Bundle::Key(5),
        bundle: None,
        urgency: Urgency::Prompt,
    };
    let pending = Policy::describe::<Observer>(context).unwrap();

    assert_eq!(pending.encoding, Encoding::Pending);
    assert_eq!(pending.body_limit, 48);
    assert_eq!(pending.bundle, Bundle::Key(5));
    assert_eq!(pending.urgency, Urgency::Ordinary);

    let target = SendSession {
        connection: 1,
        generation: 2,
        major: 1,
        minor: 0,
        native: true,
    };

    context.session = Some(target);
    assert!(Policy::describe::<Observer>(context).is_none());
    context.session = Some(SendSession { minor: 1, ..target });
    context.bundle = Some(Bundle::Common);
    context.validates = false;

    let active = Policy::describe::<Observer>(context).unwrap();

    assert_eq!(active.message, 2);
    assert_eq!(active.encoding, Encoding::Native);
    assert_eq!(active.bundle, Bundle::Common);
    assert_eq!(active.urgency, Urgency::Prompt);
    assert_eq!(active.body_limit, usize::MAX);
    assert_eq!(active.frame_limit, 96);

    context.message = u32::MAX;
    assert!(Policy::describe::<Observer>(context).is_none());
    context.session = None;
    assert!(Policy::describe::<Observer>(context).is_none());
}
