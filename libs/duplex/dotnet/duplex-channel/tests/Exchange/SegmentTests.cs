using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Exchange;

public class SegmentTests
{
    [Theory]
    [InlineData(new byte[] { 1 })]
    [InlineData(new byte[] { 1, 128 })]
    [InlineData(new byte[] { 1, 127 })]
    [InlineData(new byte[] { 1, 127, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 })]
    [InlineData(new byte[] { 1, (byte)ErrorCode.Invalid, 1 })]
    [InlineData(new byte[] { 1, (byte)ErrorCode.Invalid, 0, 127 })]
    public async Task should_stop_at_a_malformed_rejection_and_preserve_earlier_results(
        byte[] payload
    )
    {
        var fixture = new SegmentSetup();
        var first = fixture.CallAdd();
        var second = fixture.CallAdd();
        var third = fixture.CallAdd();
        fixture.Receive(
            (writer, frames) =>
            {
                SegmentSetup.WriteResult(frames, 0);
                TestFrames.WriteRawFrame(writer, frames, (uint)FrameKind.Failure, payload);
                SegmentSetup.WriteResult(frames, 2);
            }
        );
        Assert.True(first.IsCompletedSuccessfully);
        Assert.All(new[] { second, third }, call => Assert.False(call.IsCompleted));
        fixture.Receive(
            (_, frames) =>
            {
                SegmentSetup.WriteResult(frames, 1);
                SegmentSetup.WriteResult(frames, 2);
            }
        );
        Assert.All(new[] { second, third }, call => Assert.True(call.IsCompletedSuccessfully));
        var results = await Task.WhenAll(first, second, third);
        Assert.Equal([3L, 3L, 3L], results);
    }

    [Fact]
    public async Task should_settle_a_malformed_declared_failure_without_stopping_the_slice()
    {
        var fixture = new SegmentSetup();
        var call = fixture.peers.UserChannel.DivideAsync(
            new Divide(1, 0),
            TestContext.Current.CancellationToken
        );
        var next = fixture.CallAdd();
        fixture.Receive(
            (writer, frames) =>
            {
                TestFrames.WriteRawFrame(writer, frames, (uint)FrameKind.Failure, [0, 0]);
                SegmentSetup.WriteResult(frames, 1);
            }
        );
        Assert.True(next.IsCompletedSuccessfully);
        Assert.True(call.IsFaulted);
        Assert.Equal(
            ErrorCode.MalformedMessage,
            (await Assert.ThrowsAsync<ChannelException>(() => call)).Code
        );
        Assert.DoesNotContain("Cancel(id 0)", fixture.peers.Caller.Frames);
    }

    [Theory]
    [InlineData(ErrorCode.Timeout, 1, ErrorCode.Timeout)]
    [InlineData(ErrorCode.Invalid, 1, ErrorCode.Invalid)]
    [InlineData(ErrorCode.Invalid, 16, ErrorCode.Overload)]
    public async Task should_apply_the_frame_limit_to_a_padded_rejection(
        ErrorCode code,
        int padding,
        ErrorCode expected
    )
    {
        var fixture = new SegmentSetup();
        var call = fixture.CallAdd();
        var next = fixture.CallAdd();
        fixture.Receive(
            (writer, frames) =>
            {
                byte[] payload =
                    code == ErrorCode.Invalid
                        ?
                        [
                            0,
                            (byte)code,
                            (byte)((byte)Requirement.Limit - 1),
                            0,
                            .. new byte[padding],
                        ]
                        : [0, (byte)code, .. new byte[padding]];
                TestFrames.WriteRawFrame(writer, frames, (uint)FrameKind.Failure, payload);
                SegmentSetup.WriteResult(frames, 1);
            }
        );
        Assert.True(next.IsCompletedSuccessfully);
        Assert.True(call.IsFaulted);
        var error = await Assert.ThrowsAsync<ChannelException>(() => call);
        Assert.Equal(expected, error.Code);
        if (expected == ErrorCode.Invalid)
            Assert.Equal(Requirement.Limit, error.Violation?.Requirement);
        Assert.DoesNotContain("Cancel(id 0)", fixture.peers.Caller.Frames);
    }

    [Theory]
    [InlineData(FrameKind.MessageItem, 0)]
    [InlineData(FrameKind.MessageItem, 1)]
    [InlineData(FrameKind.MessageItem, 16)]
    [InlineData(FrameKind.MessageEnd, 0)]
    [InlineData(FrameKind.MessageEnd, 1)]
    [InlineData(FrameKind.MessageEnd, 16)]
    public async Task should_ignore_stray_request_segments_within_the_frame_limit(
        FrameKind kind,
        int size
    )
    {
        var fixture = new SegmentSetup();
        var call = fixture.CallAdd();
        fixture.Receive(
            (writer, frames) =>
            {
                frames.WriteMessage(
                    Add.MessageType.Id,
                    0,
                    body => AddCodec.Write(body, new Add(1, 2))
                );
                TestFrames.WriteRawFrame(writer, frames, (uint)kind, new byte[size + 1]);
            },
            Role.Client
        );
        if (size > SegmentSetup.MaxMessage)
        {
            Assert.True(call.IsFaulted);
            Assert.Equal(
                ErrorCode.Overload,
                (await Assert.ThrowsAsync<ChannelException>(() => call)).Code
            );
            return;
        }
        Assert.True(call.IsCompletedSuccessfully);
        Assert.Equal(3, await call);
    }

    [Theory]
    [InlineData(FrameKind.ResponseStart)]
    [InlineData(FrameKind.ResponseItem)]
    public async Task should_ignore_empty_markers_for_an_undeclared_response_stream(FrameKind kind)
    {
        var fixture = new SegmentSetup();
        using var cancellation = new CancellationTokenSource();
        var call = fixture.peers.UserChannel.AddAsync(new Add(1, 2), cancellation.Token);
        fixture.Receive(
            (writer, frames) => TestFrames.WriteRawFrame(writer, frames, (uint)kind, [0])
        );
        Assert.False(call.IsCompleted);
        Assert.DoesNotContain("Cancel(id 0)", fixture.peers.Caller.Frames);
        var order = fixture.peers.Caller.Transport.Order;
        var mark = order.Reserve();
        fixture.Receive((_, frames) => SegmentSetup.WriteResult(frames, 0));
        cancellation.Cancel();
        Assert.False(call.IsCompleted);
        order.Release(mark);
        fixture.peers.Hub.RunReadyWork();
        Assert.DoesNotContain("Cancel(id 0)", fixture.peers.Caller.Frames);
        Assert.True(call.IsCompletedSuccessfully);
        Assert.Equal(3, await call);
    }

    [Theory]
    [InlineData(FrameKind.ResponseStart, 1, ErrorCode.MalformedMessage)]
    [InlineData(FrameKind.ResponseItem, 1, ErrorCode.MalformedMessage)]
    [InlineData(FrameKind.ResponseStart, 16, ErrorCode.Overload)]
    [InlineData(FrameKind.ResponseItem, 16, ErrorCode.Overload)]
    public async Task should_cancel_on_payload_for_an_undeclared_response_stream(
        FrameKind kind,
        int size,
        ErrorCode expected
    )
    {
        var fixture = new SegmentSetup();
        var call = fixture.CallAdd();
        fixture.Receive(
            (writer, frames) =>
                TestFrames.WriteRawFrame(writer, frames, (uint)kind, new byte[size + 1])
        );
        Assert.Contains("Cancel(id 0)", fixture.peers.Caller.Frames);
        Assert.True(call.IsFaulted);
        Assert.Equal(expected, (await Assert.ThrowsAsync<ChannelException>(() => call)).Code);
    }

    [Theory]
    [InlineData(FrameKind.ResponseStart)]
    [InlineData(FrameKind.ResponseItem)]
    public async Task should_cancel_an_oversized_response_before_unrelated_fragments_finish(
        FrameKind kind
    )
    {
        var fixture = new SegmentSetup();
        using var count = fixture.peers.UserChannel.Count(
            new Count(1),
            TestContext.Current.CancellationToken
        );
        fixture.peers.Hub.RunReadyWork();
        fixture.peers.Caller.Frames.Clear();
        var order = fixture.peers.Caller.Transport.Order;
        var mark = order.Reserve();
        fixture.Receive(
            (writer, frames) =>
            {
                TestFrames.WriteRawFrame(
                    writer,
                    frames,
                    (uint)kind,
                    new byte[SegmentSetup.MaxMessage + 2]
                );
                TestFrames.WriteRawFrame(
                    writer,
                    frames,
                    (uint)kind,
                    new byte[SegmentSetup.MaxMessage + 2]
                );
            }
        );
        Assert.True(count.Result.IsFaulted);
        Assert.Equal(["Cancel(id 0)"], fixture.peers.Caller.Frames);
        var error = await Assert.ThrowsAsync<ChannelException>(() => count.Result);
        Assert.Equal(ErrorCode.Overload, error.Code);
        order.Release(mark);
        fixture.peers.Hub.RunReadyWork();
        Assert.Equal(["Cancel(id 0)"], fixture.peers.Caller.Frames);
    }

    [Theory]
    [InlineData(FrameKind.ResponseEnd)]
    [InlineData(FrameKind.Failure)]
    public async Task should_ignore_oversized_items_after_a_pending_terminal(FrameKind kind)
    {
        var fixture = new SegmentSetup();
        var call = fixture.CallAdd();
        var order = fixture.peers.Caller.Transport.Order;
        var mark = order.Reserve();
        fixture.Receive(
            (writer, frames) =>
            {
                var payload = new byte[SegmentSetup.MaxMessage + 2];
                payload[1] = (byte)ErrorCode.Timeout;
                TestFrames.WriteRawFrame(writer, frames, (uint)kind, payload);
                TestFrames.WriteRawFrame(writer, frames, (uint)FrameKind.ResponseItem, payload);
            }
        );
        Assert.False(call.IsCompleted);
        Assert.DoesNotContain("Cancel(id 0)", fixture.peers.Caller.Frames);
        order.Release(mark);
        fixture.peers.Hub.RunReadyWork();
        Assert.True(call.IsFaulted);
        Assert.Equal(
            ErrorCode.Overload,
            (await Assert.ThrowsAsync<ChannelException>(() => call)).Code
        );
        Assert.DoesNotContain("Cancel(id 0)", fixture.peers.Caller.Frames);
    }

    [Theory]
    [InlineData(FrameKind.ResponseItem)]
    [InlineData(FrameKind.ResponseStart)]
    [InlineData(FrameKind.ResponseEnd)]
    public async Task should_require_one_start_before_stream_items_and_success(FrameKind kind)
    {
        var fixture = new SegmentSetup();
        using var count = fixture.peers.UserChannel.Count(
            new Count(1),
            TestContext.Current.CancellationToken
        );
        fixture.Receive(
            (writer, frames) =>
            {
                if (kind == FrameKind.ResponseStart)
                    frames.WriteSegment(
                        kind,
                        0,
                        body => CountCodec.ResponseStartOperations.WriteValue(Phase.Active, body)
                    );
                TestFrames.WriteRawFrame(writer, frames, (uint)kind, [0, (byte)Phase.Active]);
            }
        );
        Assert.Equal(
            kind != FrameKind.ResponseEnd,
            fixture.peers.Caller.Frames.Contains("Cancel(id 0)")
        );
        Assert.True(count.Result.IsFaulted);
        Assert.Equal(
            ErrorCode.MalformedMessage,
            (await Assert.ThrowsAsync<ChannelException>(() => count.Result)).Code
        );
    }
}
