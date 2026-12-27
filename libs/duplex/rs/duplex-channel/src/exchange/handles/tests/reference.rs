#[path = "support/reference.rs"]
mod support;

use std::pin::pin;
use std::task::Poll;

use duplex_transport::frame::MessageSegment;
use support::{FakeExchangeIo, LifecycleCall};

use super::{ExchangeRef, Release};
use crate::codec::{Body, StreamCodec};
use crate::exchange::Event;
use crate::exchange::handles::{
    IncomingStream, PendingResponse, Responder, ResponseStream, StreamResponder, StreamWriter,
};

#[test]
fn should_release_a_write_wait_once_on_completion_or_cancellation() {
    let io = FakeExchangeIo::new();
    let outgoing = io.outgoing();
    let exchange = ExchangeRef::new(outgoing.channel, outgoing.message, Release::Output);
    let mut immediate = pin!(exchange.wait_for_output(|_, _, _| Poll::Ready(Ok(()))));

    assert_eq!(
        FakeExchangeIo::poll_once(immediate.as_mut()),
        Poll::Ready(Ok(()))
    );
    assert_eq!(io.calls(), Vec::<LifecycleCall>::new());

    for complete in [true, false] {
        let mut polls = 0;
        let mut wait = Box::pin(exchange.wait_for_output(|_, _, _| {
            polls += 1;

            if polls == 3 {
                Poll::Ready(Ok(()))
            } else {
                Poll::Pending
            }
        }));

        assert!(FakeExchangeIo::poll_once(wait.as_mut()).is_pending());
        assert!(FakeExchangeIo::poll_once(wait.as_mut()).is_pending());
        assert_eq!(io.calls(), Vec::<LifecycleCall>::new());
        if complete {
            assert_eq!(
                FakeExchangeIo::poll_once(wait.as_mut()),
                Poll::Ready(Ok(()))
            );
            assert_eq!(io.calls(), [LifecycleCall::CancelWriteWait]);
        }

        drop(wait);
        assert_eq!(io.take_calls(), [LifecycleCall::CancelWriteWait]);
    }
}

#[test]
fn should_release_each_handle_once() {
    // 1. Unary PendingResponse: drop before completion cancels and releases once.
    let io = FakeExchangeIo::new();
    let pending = PendingResponse::new(
        io.outgoing(),
        FakeExchangeIo::i64_codec(),
        FakeExchangeIo::never_codec(),
    );

    drop(pending);
    assert_eq!(
        io.take_calls(),
        vec![LifecycleCall::CancelMessage, LifecycleCall::Release]
    );

    // 2. Unary PendingResponse: polling to Ready disarms drop release (already decremented by poll_outcome).
    io.push_outcome(Event::End(FakeExchangeIo::encode_i64(42)));
    {
        let mut pending = pin!(PendingResponse::new(
            io.outgoing(),
            FakeExchangeIo::i64_codec(),
            FakeExchangeIo::never_codec(),
        ));

        assert_eq!(
            FakeExchangeIo::poll_once(pending.as_mut()),
            Poll::Ready(Ok(42))
        );
    }

    assert_eq!(io.take_calls(), Vec::<LifecycleCall>::new());

    // 3. Streaming response (ResponseStream): drop before end cancels and releases input once.
    let codec = StreamCodec::<(), i64, i64, std::convert::Infallible>::new::<typecast_binary::Binary>(
        &typecast_core::StringLayout::Utf8,
        &typecast_core::StringLayout::Utf8,
        &typecast_core::StringLayout::Utf8,
        &typecast_core::StringLayout::Utf8,
    );
    let stream = ResponseStream::new(io.outgoing(), codec);

    drop(stream);
    assert_eq!(
        io.take_calls(),
        vec![LifecycleCall::CancelMessage, LifecycleCall::ReleaseInput]
    );

    // 4. Streaming response: consuming to End does not cancel on drop, releases input once.
    io.push_stream_event(Event::Start(Body::from_chunk(Vec::new())));
    io.push_stream_event(Event::End(FakeExchangeIo::encode_i64(7)));
    {
        let mut stream = ResponseStream::new(io.outgoing(), codec);

        assert_eq!(
            FakeExchangeIo::poll_once(pin!(stream.start())),
            Poll::Ready(Ok(()))
        );
        assert_eq!(
            FakeExchangeIo::poll_once(pin!(stream.next())),
            Poll::Ready(None)
        );
        assert_eq!(
            FakeExchangeIo::poll_once(pin!(stream.end())),
            Poll::Ready(Ok(7))
        );
    }

    assert_eq!(io.take_calls(), vec![LifecycleCall::ReleaseInput]);

    // 5. Request stream + unary response (StreamWriter + PendingResponse):
    //    finishing StreamWriter writes MessageEnd and releases output once; dropping PendingResponse
    //    cancels and releases message once.
    let outgoing = io.outgoing();
    let writer = StreamWriter::new(
        &outgoing,
        FakeExchangeIo::unit_codec(),
        FakeExchangeIo::i64_codec(),
    );
    let pending = PendingResponse::new(
        outgoing,
        FakeExchangeIo::i64_codec(),
        FakeExchangeIo::never_codec(),
    );

    assert_eq!(
        FakeExchangeIo::poll_once(pin!(writer.finish())),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        io.take_calls(),
        vec![
            LifecycleCall::WriteStream(MessageSegment::MessageEnd),
            LifecycleCall::ReleaseOutput,
        ]
    );
    drop(pending);
    assert_eq!(
        io.take_calls(),
        vec![LifecycleCall::CancelMessage, LifecycleCall::Release]
    );

    // 6. Bidirectional stream (StreamWriter + ResponseStream): dropping both unfinished cancels
    //    and releases each side once.
    let outgoing = io.outgoing();
    let writer = StreamWriter::new(
        &outgoing,
        FakeExchangeIo::unit_codec(),
        FakeExchangeIo::i64_codec(),
    );
    let response = ResponseStream::new(outgoing, codec);

    drop(writer);
    drop(response);
    assert_eq!(
        io.take_calls(),
        vec![
            LifecycleCall::CancelMessage,
            LifecycleCall::ReleaseOutput,
            LifecycleCall::CancelMessage,
            LifecycleCall::ReleaseInput,
        ]
    );

    // 7. Inbound unary Responder: respond finishes once without rejecting on drop.
    let responder = Responder::new(
        &io.incoming(),
        FakeExchangeIo::i64_codec(),
        FakeExchangeIo::never_codec(),
    );

    responder.respond(9);
    assert_eq!(
        io.take_calls(),
        vec![LifecycleCall::FinishResponse(MessageSegment::ResponseEnd)]
    );

    // 8. Inbound unary Responder: dropping without responding rejects once.
    let responder = Responder::new(
        &io.incoming(),
        FakeExchangeIo::i64_codec(),
        FakeExchangeIo::never_codec(),
    );

    drop(responder);
    assert_eq!(io.take_calls(), vec![LifecycleCall::Reject]);

    // 9. Inbound unary Responder: explicit reject() calls reject once and disarms drop, and
    //    is_complete() reflects ExchangeLifetime::is_complete.
    io.set_complete(true);

    let responder = Responder::new(
        &io.incoming(),
        FakeExchangeIo::i64_codec(),
        FakeExchangeIo::never_codec(),
    );

    assert!(responder.is_complete());
    responder.reject(duplex_core::definition::ErrorCode::UnhandledMessage);
    assert_eq!(io.take_calls(), vec![LifecycleCall::Reject]);
    io.set_complete(false);

    // 10. Inbound streaming responder + IncomingStream:
    //     start transfers ownership, ItemWriter::end finishes response & releases output once,
    //     IncomingStream drop releases input once.
    let incoming = io.incoming();
    let input_stream = IncomingStream::new(
        &incoming,
        FakeExchangeIo::unit_codec(),
        FakeExchangeIo::i64_codec(),
    );
    let stream_responder = StreamResponder::new(&incoming, codec);
    let item_writer = stream_responder.start(());

    item_writer.end(11);
    drop(input_stream);
    assert_eq!(
        io.calls(),
        vec![
            LifecycleCall::Respond(MessageSegment::ResponseStart),
            LifecycleCall::FinishResponse(MessageSegment::ResponseEnd),
            LifecycleCall::ReleaseOutput,
            LifecycleCall::ReleaseInput,
        ]
    );
}
