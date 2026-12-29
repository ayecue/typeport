use std::cell::RefCell;
use std::convert::Infallible;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use duplex_channel::{HandlerError, HandlerThread};
use duplex_core::ErrorCode;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::Error;

use crate::support::handler::gate::Gate;
use crate::support::handler::jobs_client as caller;
use crate::support::handler::jobs_provider::{Check, Confirm, Count, JobFailure, Run};
use crate::support::handler::pair::JobPair;

#[test]
fn should_run_calls_one_at_a_time_in_arrival_order_while_the_transport_responds() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = JobPair::start_thread();
        let (release, gate) = Gate::create();
        let mut record = pair.handle_runs(&thread, gate);
        let calls = [7, 8, 9].map(|number| {
            pair.caller
                .send(&caller::Run { number })
                .expect("the call is sent")
        });

        for number in [7, 8, 9] {
            record.await_arrival(number).await;
        }

        pair.worker
            .handle(|_: Check, responder, _next| responder.respond(true));

        let check = pair
            .caller
            .send(&caller::Check {})
            .expect("the check is sent");

        assert_eq!(check.await, Ok(true), "the transport thread stays free");

        release.send(()).expect("the first call waits");

        for (call, call_count) in calls.into_iter().zip(1..) {
            assert_eq!(call.await, Ok(call_count));
        }

        assert_eq!(record.numbers(), [7, 8, 9]);
    });
}

#[test]
fn should_skip_a_waiting_call_that_its_caller_cancelled() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = JobPair::start_thread();
        let (release, gate) = Gate::create();
        let mut record = pair.handle_runs(&thread, gate);
        let first_call = pair
            .caller
            .send(&caller::Run { number: 1 })
            .expect("the call is sent");
        let cancelled_call = pair
            .caller
            .send(&caller::Run { number: 2 })
            .expect("the call is sent");

        record.await_arrival(1).await;
        record.await_arrival(2).await;
        drop(cancelled_call);

        let last_call = pair
            .caller
            .send(&caller::Run { number: 3 })
            .expect("the call is sent");

        record.await_arrival(3).await;
        release.send(()).expect("the first call waits");

        assert_eq!(first_call.await, Ok(1));
        assert_eq!(last_call.await, Ok(2));
        assert_eq!(record.numbers(), [1, 3]);
    });
}

#[test]
fn should_continue_after_the_caller_cancels_a_running_call() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = JobPair::start_thread();
        let (release, gate) = Gate::create();
        let mut record = pair.handle_runs(&thread, gate);
        let cancelled_call = pair
            .caller
            .send(&caller::Run { number: 1 })
            .expect("the call is sent");

        record.await_arrival(1).await;
        drop(cancelled_call);

        let next_call = pair
            .caller
            .send(&caller::Run { number: 2 })
            .expect("the call is sent");

        record.await_arrival(2).await;
        release.send(()).expect("the first call waits");

        assert_eq!(next_call.await, Ok(2), "the running call completes");
        assert_eq!(record.numbers(), [1, 2]);
    });
}

#[test]
fn should_fail_waiting_calls_and_finish_the_current_one_when_dropped() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = JobPair::start_thread();
        let (release, gate) = Gate::create();
        let mut record = pair.handle_runs(&thread, gate);
        let current_call = pair
            .caller
            .send(&caller::Run { number: 1 })
            .expect("the call is sent");
        let waiting_call = pair
            .caller
            .send(&caller::Run { number: 2 })
            .expect("the call is sent");

        record.await_arrival(1).await;
        record.await_arrival(2).await;
        drop(thread.take());

        assert_eq!(
            waiting_call.await,
            Err(Error::Failure(caller::JobFailure::ThreadEnd))
        );

        release.send(()).expect("the current call waits");

        assert_eq!(current_call.await, Ok(1));
        assert_eq!(record.numbers(), [1]);
    });
}

#[test]
fn should_fail_a_call_whose_handler_panics_and_run_the_next_one() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("panic", || 0).expect("the handler thread starts");

        pair.worker.handle(move |run: Run, responder, _next| {
            thread.respond(responder, move |call_count| {
                assert_ne!(run.number, 0, "the handler refuses zero");
                *call_count += 1;

                Ok(*call_count)
            });
        });

        let [failed_call, next_call] = [0, 1].map(|number| {
            pair.caller
                .send(&caller::Run { number })
                .expect("the call is sent")
        });

        assert_eq!(
            failed_call.await,
            Err(Error::Failure(caller::JobFailure::Panic))
        );
        assert_eq!(next_call.await, Ok(1));
    });
}

#[test]
fn should_reject_a_call_without_a_declared_failure_when_its_handler_fails() {
    for error in [
        HandlerError::Panic("a panic".to_owned()),
        HandlerError::ThreadEnd,
    ] {
        assert_eq!(Infallible::try_from(error.clone()), Err(error));
    }

    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("reject", || ()).expect("the handler thread starts");

        pair.worker.handle(move |_: Check, responder, _next| {
            thread.respond(responder, |()| panic!("the handler panics"));
        });

        let check = pair
            .caller
            .send(&caller::Check {})
            .expect("the check is sent");

        assert_eq!(
            check.await,
            Err(Error::Rejection(ErrorCode::DroppedMessage))
        );
    });
}

#[test]
fn should_return_an_error_when_the_state_panics() {
    let error = HandlerThread::<()>::start("broken", || panic!("the state panics"))
        .err()
        .expect("the start fails");

    assert_eq!(
        error.to_string(),
        "the thread broken panicked while it set up its state"
    );
}

#[test]
fn should_run_the_handlers_of_provider_calls_on_the_clients_thread() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("client", || 40).expect("the handler thread starts");

        pair.worker
            .handle(|_: Check, responder, _next| responder.respond(true));
        pair.caller
            .handle(move |confirm: caller::Confirm, responder, _next| {
                thread.respond(responder, move |state| {
                    assert_eq!(std::thread::current().name(), Some("client"));

                    Ok(*state + confirm.number)
                });
            });

        let check = pair
            .caller
            .send(&caller::Check {})
            .expect("the check is sent");

        assert_eq!(check.await, Ok(true), "the connection is active");

        let confirmation = pair
            .worker
            .send(&Confirm { number: 2 })
            .expect("the call is sent");

        assert_eq!(confirmation.await, Ok(42));
    });
}

#[test]
fn should_stream_every_item_once_and_then_the_end() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("stream", || ()).expect("the handler thread starts");

        pair.worker.handle(move |count: Count, responder, _next| {
            thread.stream(responder, 0, move |(), items| {
                for number in 1..=count.to {
                    items.send(number).map_err(|_| JobFailure::Refusal)?;
                }

                Ok(count.to * 10)
            });
        });

        for to in [0, 1, 20] {
            let mut numbers = pair
                .caller
                .send(&caller::Count { to })
                .expect("the call is sent");
            let mut received_numbers = Vec::new();

            while let Some(number) = numbers.next().await {
                received_numbers.push(number.expect("the item is readable"));
            }

            assert_eq!(received_numbers, (1..=to).collect::<Vec<_>>());
            assert_eq!(numbers.end().await, Ok(to * 10));
        }
    });
}

#[test]
fn should_send_the_items_before_the_failure_of_a_stream() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("failure", || ()).expect("the handler thread starts");

        pair.worker.handle(move |count: Count, responder, _next| {
            thread.stream(responder, 4, move |(), items| {
                items.send(1).map_err(|_| JobFailure::ThreadEnd)?;
                assert_ne!(count.to, 0, "the handler refuses zero");

                Err(JobFailure::Refusal)
            });
        });

        for (to, failure) in [
            (0, caller::JobFailure::Panic),
            (1, caller::JobFailure::Refusal),
        ] {
            let mut numbers = pair
                .caller
                .send(&caller::Count { to })
                .expect("the call is sent");

            assert_eq!(numbers.next().await, Some(Ok(1)));
            assert_eq!(numbers.end().await, Err(Error::Failure(failure)));
        }
    });
}

#[test]
fn should_block_the_handler_while_the_caller_pauses_and_lose_no_item() {
    const BUFFER: usize = 2;
    const ITEM_COUNT: u32 = 100;

    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("paused", || ()).expect("the handler thread starts");
        let send_count = Arc::new(AtomicU32::new(0));

        pair.worker.handle({
            let send_count = Arc::clone(&send_count);

            move |count: Count, responder, _next| {
                let send_count = Arc::clone(&send_count);

                thread.stream(responder, BUFFER, move |(), items| {
                    for number in 1..=count.to {
                        items.send(number).map_err(|_| JobFailure::Refusal)?;
                        send_count.store(number, Ordering::Release);
                    }

                    Ok(count.to)
                });
            }
        });

        let mut numbers = pair
            .caller
            .send(&caller::Count { to: ITEM_COUNT })
            .expect("the call is sent");

        assert_eq!(numbers.next().await, Some(Ok(1)));
        tokio::time::sleep(Duration::from_millis(200)).await;

        let pause_count = send_count.load(Ordering::Acquire);
        // The received item, the window, the item the relay waits with and the buffer.
        let send_limit = 1 + JobPair::WINDOW + 1 + u32::try_from(BUFFER).expect("a small buffer");

        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(send_count.load(Ordering::Acquire), pause_count);
        assert!(pause_count <= send_limit, "{pause_count} past {send_limit}");

        for number in 2..=ITEM_COUNT {
            assert_eq!(numbers.next().await, Some(Ok(number)));
        }

        assert_eq!(numbers.next().await, None);
        assert_eq!(numbers.end().await, Ok(ITEM_COUNT));
    });
}

#[test]
fn should_cancel_the_writer_once_the_caller_drops_the_stream() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("cancel", || 0).expect("the handler thread starts");
        let (report, mut reports) = tokio::sync::mpsc::unbounded_channel();

        pair.worker.handle(move |count: Count, responder, _next| {
            let report = report.clone();

            thread.stream(responder, 1, move |call_count, items| {
                *call_count += 1;

                let send_count = (1..=count.to)
                    .take_while(|number| items.send(*number).is_ok())
                    .count();
                let _ = report.send((
                    *call_count,
                    send_count < 1_000_000,
                    items.has_cancellation(),
                    items.send(0).is_err(),
                ));

                Ok(count.to)
            });
        });

        let mut numbers = pair
            .caller
            .send(&caller::Count { to: 1_000_000 })
            .expect("the call is sent");

        assert_eq!(numbers.next().await, Some(Ok(1)));
        drop(numbers);

        assert_eq!(
            tokio::time::timeout(JobPair::DEADLINE, reports.recv()).await,
            Ok(Some((1, true, true, true)))
        );

        let next_numbers = pair
            .caller
            .send(&caller::Count { to: 0 })
            .expect("the call is sent");

        assert_eq!(next_numbers.end().await, Ok(0), "the thread is free");
        assert_eq!(
            reports.recv().await.map(|(call_count, ..)| call_count),
            Some(2),
            "each handler runs once"
        );
    });
}

#[test]
fn should_skip_a_waiting_stream_that_its_caller_cancelled() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("skip", || 0).expect("the handler thread starts");
        let (release, gate) = Gate::create();
        let (arrival_sender, mut arrivals) = tokio::sync::mpsc::unbounded_channel();
        let gate_slot = RefCell::new(Some(gate));

        pair.worker.handle(move |count: Count, responder, _next| {
            let gate = gate_slot.take();

            thread.stream(responder, 1, move |call_count, _items| {
                if let Some(gate) = gate {
                    gate.wait();
                }

                *call_count += 1;

                Ok(*call_count)
            });

            let _ = arrival_sender.send(count.to);
        });

        let [first_call, cancelled_call] = [1, 2].map(|to| {
            pair.caller
                .send(&caller::Count { to })
                .expect("the call is sent")
        });

        assert_eq!(arrivals.recv().await, Some(1));
        assert_eq!(arrivals.recv().await, Some(2));
        drop(cancelled_call);

        let last_call = pair
            .caller
            .send(&caller::Count { to: 3 })
            .expect("the call is sent");

        assert_eq!(arrivals.recv().await, Some(3));
        release.send(()).expect("the first call waits");

        assert_eq!(first_call.end().await, Ok(1));
        assert_eq!(last_call.end().await, Ok(2));
    });
}

#[test]
fn should_cancel_the_writer_once_the_channel_closes() {
    LocalRuntime::run(async {
        let pair = JobPair::connect();
        let thread = HandlerThread::start("closed", || ()).expect("the handler thread starts");
        let (report, reports) = mpsc::channel();

        pair.worker.handle(move |count: Count, responder, _next| {
            let report = report.clone();

            thread.stream(responder, 1, move |(), items| {
                let has_failure = (1..=count.to).any(|number| items.send(number).is_err());
                let _ = report.send((has_failure, items.has_cancellation()));

                Ok(count.to)
            });
        });

        let mut numbers = pair
            .caller
            .send(&caller::Count { to: 1_000_000 })
            .expect("the call is sent");

        assert_eq!(numbers.next().await, Some(Ok(1)));
        pair.worker.close(ErrorCode::ClosedChannel);

        let report = tokio::task::spawn_blocking(move || reports.recv_timeout(JobPair::DEADLINE));

        assert_eq!(report.await.expect("the wait completes"), Ok((true, true)));
        while let Some(Ok(_)) = numbers.next().await {}

        assert!(matches!(numbers.end().await, Err(Error::ChannelEnd(_))));
    });
}
