use std::cell::Cell;
use std::rc::Rc;

use duplex_channel::SendOptions;
use duplex_core::ErrorCode;
use duplex_strategy::{BatchPolicy, Bundle, Encoding, SendDescription, Urgency};
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_client::{Add, Reset};
use duplex_test_support::future::Executor;
use duplex_transport::Error;

use crate::support::CalculatorFixture;
use crate::support::lifecycle::{LifecycleDriver, MAX_BUFFERED_BYTES};
use crate::support::policy::{BatchCodec, BatchFixture};
use crate::support::validation::ValidationFixture;

#[test]
fn should_enforce_stricter_policy_limits_at_admission_without_replaying_rejections() {
    let fixture = BatchFixture::create(|context| {
        let mut description = context.describe_default();

        if context.session.is_some() {
            match description.bundle {
                Bundle::Key(1) => description.frame_limit = 1,
                Bundle::Key(2) => description.body_limit = 1,
                _ => {}
            }
        }

        Some(description)
    });
    let user = &fixture.user;
    let driver = fixture.transport.driver();
    let add = Add { a: 12, b: 23 };
    let log = CalculatorFixture::create_log("accepted");
    let frame = SendOptions {
        bundle: Some(Bundle::Key(1)),
    };
    let body = SendOptions {
        bundle: Some(Bundle::Key(2)),
    };
    let pending = user.send_with(&add, frame).unwrap();

    user.send_with(&log, body).unwrap();
    user.send(&log).unwrap();
    driver.set_pressure(MAX_BUFFERED_BYTES);
    fixture.accept(1);
    assert_eq!(
        user.send_prompt(&log),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    driver.set_pressure(0);
    fixture.transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&fixture.clock);
    assert_eq!(
        Executor::poll_ready_output(pending),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(
        user.send_with(&add, frame).err(),
        Some(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(
        user.send_with(&log, frame),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert!(matches!(user.send_with(&log, body), Err(Error::Invalid(_))));
    LifecycleDriver::drain_tasks(&fixture.clock);
    assert_eq!(driver.message_bodies(), [BinaryCodec::encode_bytes(&log)]);
}

#[test]
fn should_reject_custom_descriptions_that_change_the_message_or_exceed_authority() {
    let policies: [BatchPolicy; 5] = [
        |context| {
            Some(SendDescription {
                message: context.message + 1,
                ..context.describe_default()
            })
        },
        |context| {
            Some(SendDescription {
                encoding: Encoding::Pending,
                ..context.describe_default()
            })
        },
        |context| {
            Some(SendDescription {
                encoding: Encoding::Convert,
                ..context.describe_default()
            })
        },
        |context| {
            Some(SendDescription {
                frame_limit: context.frame_limit + 1,
                ..context.describe_default()
            })
        },
        |context| {
            Some(SendDescription {
                body_limit: context.declared_limit + 1,
                ..context.describe_default()
            })
        },
    ];

    for policy in policies {
        let fixture = BatchFixture::create(policy);

        fixture.accept(1);
        assert_eq!(
            fixture.user.send(&CalculatorFixture::create_log("invalid")),
            Err(Error::Unavailable)
        );
        assert!(matches!(
            fixture.user.send(&ValidationFixture::create_divide(13)),
            Err(Error::Invalid(_))
        ));
        LifecycleDriver::drain_tasks(&fixture.clock);
        assert_eq!(
            fixture.transport.driver().message_bodies(),
            Vec::<Vec<u8>>::new()
        );
    }
}

#[test]
fn should_require_the_negotiated_codec_even_for_queued_output() {
    let fixture = BatchFixture::attach(
        |context| {
            let mut description = context.describe_default();

            if context.session.is_some() && context.bundle != Some(Bundle::Key(3)) {
                description.encoding = Encoding::Native;
            }

            Some(description)
        },
        Some(Rc::new(BatchCodec)),
    );
    let log = CalculatorFixture::create_log("convert");
    let convert = SendOptions {
        bundle: Some(Bundle::Key(3)),
    };

    fixture.user.send(&log).unwrap();
    fixture.user.send_with(&log, convert).unwrap();
    fixture.accept(1);
    assert_eq!(fixture.user.send(&log), Err(Error::Unavailable));
    fixture.user.send_with(&log, convert).unwrap();
    LifecycleDriver::drain_tasks(&fixture.clock);
    assert_eq!(
        fixture.transport.driver().message_bodies(),
        [vec![1, 0], vec![1, 0]]
    );
}

#[test]
fn should_check_native_minor_and_apply_policy_prompt_only_after_commit() {
    let fixture = BatchFixture::create(|context| {
        let mut description = context.describe_default();

        if context.session.is_some() {
            description.urgency = Urgency::Prompt;
        }

        Some(description)
    });
    let driver = fixture.transport.driver();
    let log = CalculatorFixture::create_log("prompt");

    fixture.user.send(&Reset {}).unwrap();
    fixture.user.send(&log).unwrap();
    assert_eq!(driver.message_bodies(), Vec::<Vec<u8>>::new());
    fixture.accept(0);
    assert_eq!(driver.message_bodies(), [BinaryCodec::encode_bytes(&log)]);
    LifecycleDriver::drain_tasks(&fixture.clock);
    assert_eq!(fixture.user.send(&Reset {}), Err(Error::Unavailable));
    fixture.user.send(&log).unwrap();
    assert_eq!(driver.message_bodies().len(), 2);
}

#[test]
fn should_revalidate_the_attempt_and_generation_after_policy_callbacks() {
    thread_local! {
        static CALLBACK: Cell<Option<Box<dyn FnOnce()>>> = const { Cell::new(None) };
    }

    let fixture = BatchFixture::create(|context| {
        if let Some(callback) = CALLBACK.take() {
            callback();
        }

        Some(context.describe_default())
    });
    let log = CalculatorFixture::create_log("stale");
    let transport = fixture.transport.clone();

    CALLBACK.set(Some(Box::new(move || {
        transport.driver().acknowledge_calculator(1);
    })));
    assert!(matches!(fixture.user.send(&log), Err(Error::ChannelEnd(_))));
    assert!(fixture.user.connection().is_some());

    let user = fixture.user.clone();

    CALLBACK.set(Some(Box::new(move || user.close(ErrorCode::ClosedChannel))));
    assert_eq!(
        fixture.user.send_prompt(&log),
        Err(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );
    LifecycleDriver::drain_tasks(&fixture.clock);
    assert_eq!(
        fixture.transport.driver().message_bodies(),
        Vec::<Vec<u8>>::new()
    );
}
