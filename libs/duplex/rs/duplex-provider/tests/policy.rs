use duplex_provider_strategy::Session;
use duplex_provider_strategy_batch::Policy;
use duplex_strategy::{Bundle, Encoding, SendContext, SendSession, Urgency};
use duplex_test_support::fixtures::tracking_provider::{Status, Tracker};

#[test]
fn should_choose_conversion_only_for_accepted_legacy_sessions() {
    let mut context = SendContext {
        message: 1,
        since: 1,
        session: None,
        frame_limit: 96,
        validates: true,
        declared_limit: 48,
        default_bundle: Bundle::Key(5),
        bundle: None,
        urgency: Urgency::Prompt,
    };
    let pending = Policy::describe::<Tracker>(context).unwrap();

    assert_eq!(pending.encoding, Encoding::Pending);
    assert_eq!(pending.body_limit, usize::MAX);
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
    assert!(Policy::describe::<Tracker>(context).is_none());
    assert!(Session::new(target).verify_snapshot::<Status>().is_err());

    let legacy = SendSession {
        major: 0,
        native: false,
        ..target
    };

    context.session = Some(legacy);
    assert_eq!(
        Policy::describe::<Tracker>(context).unwrap().encoding,
        Encoding::Convert
    );
    assert!(Session::new(legacy).verify_snapshot::<Status>().is_err());

    context.session = Some(SendSession { minor: 1, ..target });
    context.bundle = Some(Bundle::Key(7));

    let active = Policy::describe::<Tracker>(context).unwrap();

    assert_eq!(active.encoding, Encoding::Native);
    assert_eq!(active.bundle, Bundle::Key(7));
    assert_eq!(active.urgency, Urgency::Prompt);
    assert_eq!(active.body_limit, usize::MAX);
    assert_eq!(active.frame_limit, 96);

    context.message = u32::MAX;
    assert!(Policy::describe::<Tracker>(context).is_none());
    context.session = Some(legacy);
    assert!(Policy::describe::<Tracker>(context).is_none());
}
