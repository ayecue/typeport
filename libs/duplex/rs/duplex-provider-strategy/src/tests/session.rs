use duplex_strategy::{DeliveryError, SendSession};

use crate::Session;
use crate::test_support::{
    FirstMessage, FutureMessage, MismatchedLimit, ProviderPeer, SecondMessage,
};

#[test]
fn should_verify_only_identical_sessions() {
    let target = SendSession {
        connection: 7,
        generation: 11,
        major: 2,
        minor: 3,
        native: true,
    };
    let session = Session::<ProviderPeer>::new(target);

    assert_eq!(session.target(), target);
    assert_eq!(session.verify(target), Ok(()));

    let copied = session;

    assert_eq!(copied.target(), target);

    for changed in [
        SendSession {
            connection: 8,
            ..target
        },
        SendSession {
            generation: 12,
            ..target
        },
        SendSession { major: 3, ..target },
        SendSession { minor: 4, ..target },
        SendSession {
            native: false,
            ..target
        },
    ] {
        assert_eq!(session.verify(changed), Err(DeliveryError::Unavailable));
    }
}

#[test]
fn should_support_native_peer_major_at_or_above_requested_minor() {
    let target = SendSession {
        connection: 7,
        generation: 11,
        major: 2,
        minor: 3,
        native: true,
    };
    let session: Session = Session::new(target);

    assert!(session.supports::<ProviderPeer>(0));
    assert!(session.supports::<ProviderPeer>(3));
    assert!(!session.supports::<ProviderPeer>(4));
    assert!(!session.supports::<ProviderPeer>(u16::MAX));
    assert!(
        !Session::new(SendSession {
            native: false,
            ..target
        })
        .supports::<ProviderPeer>(0)
    );
    assert!(!Session::new(SendSession { major: 1, ..target }).supports::<ProviderPeer>(0));
    assert!(!Session::new(SendSession { major: 3, ..target }).supports::<ProviderPeer>(0));
}

#[test]
fn should_verify_snapshots_against_both_session_support_and_catalog() {
    let target = SendSession {
        connection: 7,
        generation: 11,
        major: 2,
        minor: 3,
        native: true,
    };

    assert_eq!(
        Session::<ProviderPeer>::new(target).verify_snapshot::<FirstMessage>(),
        Ok(())
    );
    assert_eq!(
        Session::<ProviderPeer>::new(target).verify_snapshot::<SecondMessage>(),
        Ok(())
    );
    assert_eq!(
        Session::<ProviderPeer>::new(SendSession { minor: 2, ..target })
            .verify_snapshot::<SecondMessage>(),
        Err(DeliveryError::Unavailable)
    );
    assert_eq!(
        Session::<ProviderPeer>::new(SendSession { minor: 4, ..target })
            .verify_snapshot::<FutureMessage>(),
        Err(DeliveryError::Unavailable)
    );
    assert_eq!(
        Session::<ProviderPeer>::new(target).verify_snapshot::<MismatchedLimit>(),
        Err(DeliveryError::Unavailable)
    );
    assert_eq!(
        Session::<ProviderPeer>::new(SendSession {
            native: false,
            ..target
        })
        .verify_snapshot::<FirstMessage>(),
        Err(DeliveryError::Unavailable)
    );
}
