#[path = "tests/support/connection.rs"]
mod connection;
#[path = "tests/support/sink.rs"]
mod sink;

use std::sync::mpsc::{RecvTimeoutError, sync_channel};

use connection::Connection;
use sink::BlockedSink;

use super::*;
use crate::worker::Status;

#[tokio::test]
async fn should_reclaim_a_turn_when_the_requester_stops_sampling() {
    LocalSet::new()
        .run_until(async {
            let (worker, sink) = BlockedSink::start(2, 1);
            let mut first = worker.register().unwrap();
            let mut second = worker.register().unwrap();
            let (transport, _peer) = Connection::start();

            first.add_transport(transport.metrics(), None).unwrap();
            second.add_transport(transport.metrics(), None).unwrap();

            let now = Instant::now();

            assert_eq!(first.tick(now), Status::Submitted);
            sink.expect_sampler(0);
            assert_eq!(second.tick(now), Status::Skipped);
            sink.release();

            let deadline = Instant::now() + Duration::from_secs(2);

            while first.tick(now) == Status::Skipped {
                assert!(
                    Instant::now() < deadline,
                    "inactive owner prevented another grant"
                );
                tokio::task::yield_now().await;
            }

            sink.expect_sampler(0);
            sink.release();
            assert_eq!(worker.shutdown(deadline).await.outstanding, 0);
        })
        .await;
}

#[tokio::test]
async fn should_release_the_sink_with_live_handles() {
    let (sender, receiver) = sync_channel(1);
    let worker = ExportWorker::start(
        1,
        1,
        1,
        || {},
        move |_| {
            sender.send(()).unwrap();

            Ok(())
        },
    )
    .unwrap();
    let clone = worker.clone();
    let sampler = clone.register().unwrap();

    worker
        .shutdown(Instant::now() + Duration::from_secs(2))
        .await;
    assert_eq!(
        receiver.recv_timeout(Duration::from_secs(2)),
        Err(RecvTimeoutError::Disconnected)
    );
    drop((clone, sampler));
}

#[tokio::test]
async fn should_discard_the_queue_at_the_deadline() {
    LocalSet::new()
        .run_until(async {
            let (worker, sink) = BlockedSink::start(2, 2);
            let mut first = worker.register().unwrap();
            let mut second = worker.register().unwrap();
            let (transport, _peer) = Connection::start();

            first.add_transport(transport.metrics(), None).unwrap();
            second.add_transport(transport.metrics(), None).unwrap();
            assert_eq!(first.tick(Instant::now()), Status::Submitted);
            sink.expect_sampler(0);
            assert_eq!(second.tick(Instant::now()), Status::Submitted);

            let deadline = Instant::now() + Duration::from_millis(5);
            let summary = time::timeout(Duration::from_secs(2), worker.shutdown(deadline))
                .await
                .unwrap();

            assert!(Instant::now() >= deadline);
            assert_eq!((summary.discarded, summary.outstanding), (1, 1));
            sink.release();
            sink.expect_stop();

            let summary = worker.shutdown(Instant::now()).await;

            assert_eq!((summary.discarded, summary.outstanding), (1, 0));
        })
        .await;
}

#[tokio::test]
async fn should_rotate_among_active_owners_in_fixed_tick_order() {
    LocalSet::new()
        .run_until(async {
            let (worker, sink) = BlockedSink::start(3, 1);
            let (transport, _peer) = Connection::start();
            let mut samplers = [(); 3].map(|()| {
                let mut sampler = worker.register().unwrap();

                sampler.add_transport(transport.metrics(), None).unwrap();

                sampler
            });
            let deadline = Instant::now() + Duration::from_secs(2);

            for expected in [0, 1, 2, 0, 1, 2] {
                loop {
                    let mut submitted = false;

                    for sampler in &mut samplers {
                        match sampler.tick(Instant::now()) {
                            Status::Submitted => submitted = true,
                            Status::Skipped => (),
                            status => panic!("unexpected status: {status:?}"),
                        }
                    }

                    if submitted {
                        break;
                    }

                    assert!(Instant::now() < deadline);
                    tokio::task::yield_now().await;
                }

                sink.expect_sampler(expected);
                sink.release();
            }

            assert_eq!(worker.shutdown(deadline).await.outstanding, 0);
        })
        .await;
}

#[tokio::test]
async fn should_drain_before_the_deadline_and_reject_new_work_on_all_handles() {
    LocalSet::new()
        .run_until(async {
            let (worker, sink) = BlockedSink::start(3, 2);
            let mut first = worker.register().unwrap();
            let mut second = worker.register().unwrap();
            let (transport, _peer) = Connection::start();

            first.add_transport(transport.metrics(), None).unwrap();
            second.add_transport(transport.metrics(), None).unwrap();
            assert_eq!(first.tick(Instant::now()), Status::Submitted);
            sink.expect_sampler(0);
            assert_eq!(second.tick(Instant::now()), Status::Submitted);

            let clone = worker.clone();
            let (summary, ()) = tokio::join!(
                biased;
                worker.shutdown(Instant::now() + Duration::from_secs(2)),
                async {
                    assert!(matches!(clone.register(), Err(Status::Failed)));
                    assert_eq!(first.add_transport(transport.metrics(), None), Err(Status::Failed));
                    assert_eq!(second.tick(Instant::now()), Status::Failed);
                    sink.release();
                    sink.expect_sampler(1);
                    sink.release();
                },
            );

            assert_eq!(
                (summary.failures, summary.discarded, summary.outstanding),
                (0, 0, 0)
            );
            sink.expect_stop();
        })
        .await;
}

#[tokio::test]
async fn should_discard_the_failed_and_queued_batches_on_panic() {
    LocalSet::new()
        .run_until(async {
            let (worker, sink) = BlockedSink::start(2, 2);
            let mut first = worker.register().unwrap();
            let mut second = worker.register().unwrap();
            let (transport, _peer) = Connection::start();

            first.add_transport(transport.metrics(), None).unwrap();
            second.add_transport(transport.metrics(), None).unwrap();
            assert_eq!(first.tick(Instant::now()), Status::Submitted);
            sink.expect_sampler(0);
            drop(first);
            assert!(matches!(worker.register(), Err(Status::Full)));
            assert_eq!(second.tick(Instant::now()), Status::Submitted);
            sink.trigger_panic();
            sink.expect_stop();
            assert!(matches!(worker.register(), Err(Status::Failed)));

            let summary = worker.shutdown(Instant::now()).await;

            assert_eq!(
                (summary.failures, summary.discarded, summary.outstanding),
                (1, 2, 0)
            );
        })
        .await;
}

#[tokio::test]
async fn should_distinguish_idle_samplers_and_disabled_readers() {
    let (worker, sink) = BlockedSink::start(1, 1);
    let mut sampler = worker.register().unwrap();

    assert_eq!(sampler.tick(Instant::now()), Status::Idle);
    assert_eq!(sampler.add_transport(None, None), Err(Status::Disabled));
    assert_eq!(sampler.add_channel(None), Err(Status::Disabled));
    assert_eq!(sampler.skipped_ticks(), 0);
    drop(sampler);

    let mut replacement = worker.register().unwrap();

    worker.shutdown(Instant::now()).await;
    assert_eq!(replacement.tick(Instant::now()), Status::Failed);
    sink.expect_stop();
}

#[test]
fn should_reject_invalid_limits_before_starting_the_thread() {
    for (owners, slots, limit) in [(0, 0, 1), (2, 0, 1), (1, 2, 1), (1, 1, 0)] {
        let result = ExportWorker::start(owners, slots, limit, || {}, |_| Ok(()));

        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidInput));
    }
}

#[tokio::test]
async fn should_identify_samples_by_sampler_and_registration() {
    LocalSet::new()
        .run_until(async {
            let (send, receive) = sync_channel(1);
            let worker = ExportWorker::start(
                1,
                1,
                2,
                || {},
                move |batch| {
                    let mut output = Vec::new();

                    batch.write(&mut output)?;
                    send.send(String::from_utf8(output).unwrap()).unwrap();

                    Ok(())
                },
            )
            .unwrap();

            drop(worker.register().unwrap());

            let mut sampler = worker.register().unwrap();
            let owner = ProviderStream::prepare(
                tokio::io::empty(),
                tokio::io::sink(),
                TransportOptions::new().with_metrics(),
            );
            let channel = duplex_provider::Provider::<Calculator, _>::new(
                owner.transport(),
                ChannelOptions::without_health_checks().with_metrics(),
            )
            .listen()
            .unwrap();

            assert_eq!(
                sampler.add_transport(owner.transport().metrics(), None),
                Ok(1)
            );
            assert_eq!(sampler.add_channel(channel.metrics()), Ok(2));

            let _transport = owner.start().unwrap();

            assert_eq!(sampler.tick(Instant::now()), Status::Submitted);

            let output = receive.recv_timeout(Duration::from_secs(2)).unwrap();

            assert!(output.contains("sampler_id=1 group=1"));
            assert!(output.contains("transport_registration=1 sample_interval_ns="));
            assert!(output.contains("channel_registration=2 sample_interval_ns="));
            worker
                .shutdown(Instant::now() + Duration::from_secs(2))
                .await;
        })
        .await;
}

#[tokio::test]
async fn should_skip_a_minute_without_draining_and_release_on_failure() {
    LocalSet::new()
        .run_until(async {
            let (entered, started) = sync_channel(1);
            let (allow, blocked) = sync_channel(1);
            let worker = ExportWorker::start(
                2,
                1,
                1,
                || {},
                move |batch| {
                    entered
                        .send((batch.sampler_id, batch.transports[0].events.len()))
                        .unwrap();
                    blocked.recv().unwrap();

                    Err(io::Error::other("sink"))
                },
            )
            .unwrap();
            let mut first = worker.register().unwrap();
            let mut second = worker.register().unwrap();

            assert!(matches!(worker.register(), Err(Status::Full)));

            let options = TransportOptions::new()
                .with_metrics()
                .with_logging(LogLevel::Information, 1)
                .unwrap();
            let (a, _peer_a) = Connection::start_with(options.clone());
            let (b, _peer_b) = Connection::start_with(options);

            first
                .add_transport(a.metrics(), a.take_log_reader())
                .unwrap();
            second
                .add_transport(b.metrics(), b.take_log_reader())
                .unwrap();
            assert_eq!(second.add_transport(a.metrics(), None), Err(Status::Full));

            let time = Instant::now();

            assert_eq!(first.tick(time), Status::Submitted);
            assert_eq!(
                started.recv_timeout(Duration::from_secs(2)).unwrap(),
                (0, 0)
            );
            b.downgrade().handle_disconnect();
            for seconds in 1..=60 {
                assert_eq!(
                    second.tick(time + Duration::from_secs(seconds)),
                    Status::Skipped
                );
            }

            assert_eq!(second.skipped_ticks(), 60);
            allow.send(()).unwrap();

            let deadline = Instant::now() + Duration::from_secs(2);

            while second.tick(time + Duration::from_secs(61)) == Status::Skipped {
                assert!(Instant::now() < deadline);
                tokio::task::yield_now().await;
            }

            assert_eq!(
                started.recv_timeout(Duration::from_secs(2)).unwrap(),
                (1, 1)
            );
            allow.send(()).unwrap();

            let status = worker.shutdown(deadline).await;

            assert_eq!(
                (status.failures, status.discarded, status.outstanding),
                (2, 2, 0)
            );
        })
        .await;
}

#[tokio::test]
async fn should_bound_shutdown_while_a_sink_is_blocked() {
    LocalSet::new()
        .run_until(async {
            let (entered, started) = sync_channel(1);
            let (allow, blocked) = sync_channel(1);
            let worker = ExportWorker::start(
                1,
                1,
                1,
                || {},
                move |_| {
                    entered.send(()).unwrap();

                    let _ = blocked.recv();

                    Ok(())
                },
            )
            .unwrap();
            let mut sampler = worker.register().unwrap();
            let options = TransportOptions::new()
                .with_metrics()
                .with_logging(LogLevel::Information, 1)
                .unwrap();
            let (transport, _peer) = Connection::start_with(options);
            let local = transport.metrics().unwrap();

            sampler
                .add_transport(transport.metrics(), transport.take_log_reader())
                .unwrap();
            assert_eq!(sampler.tick(Instant::now()), Status::Submitted);
            started.recv_timeout(Duration::from_secs(2)).unwrap();
            transport.downgrade().handle_disconnect();

            let omitted = sampler.finish(Instant::now()).await;

            assert_eq!(
                (omitted.remaining_registrations, omitted.unread_events),
                (1, 1)
            );
            assert_eq!(worker.shutdown(Instant::now()).await.outstanding, 1);
            assert_eq!(
                local.read().state,
                duplex_metrics_transport::SampleState::Ended
            );
            allow.send(()).unwrap();
        })
        .await;
}
