using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Client = Typeport.Duplex.TestSupport.Calculator.Client;

public class PeerCloseTests
{
    [Fact]
    public async Task should_finish_peer_close_at_eof_despite_a_sibling_fragment()
    {
        var setup = new CloseSetup();
        var call = setup.Calculator.ConfirmAsync(new Confirm("received"), Token);
        setup.Hub.RunReadyWork();
        setup.Frames.Clear();
        setup.Calculator.OnEnd += _ => Assert.True(call.IsCompletedSuccessfully);
        setup.Calculator.OnClose += reason => setup.Events.Add($"close {reason}");
        setup.Transport.OnShutdown += () => setup.Events.Add("shutdown");
        setup.SendFirstFragment();
        setup.Send(encoder =>
        {
            CloseSetup.WriteLog(encoder);
            encoder.WriteSegment(
                FrameKind.ResponseEnd,
                0,
                body => ConfirmCodec.ResponseEndOperations.WriteValue(true, body)
            );
            CloseSetup.WriteClose(encoder);
        });
        setup.SendOpen();
        Assert.True(setup.Transport.PostEndOfStream());
        setup.Hub.RunReadyWork();

        Assert.Equal(["log", "end Denial", "close ConnectionLoss", "shutdown"], setup.Events);
        Assert.Empty(setup.Frames);
        Assert.True(await call);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_interrupt_pending_peer_close_on_hub_stop_or_disconnect(bool stop)
    {
        var setup = new CloseSetup();
        setup.Transport.OnShutdown += () => setup.Events.Add("shutdown");
        setup.SendFirstFragment();
        setup.SendLogAndClose();
        Assert.True(setup.Transport.PostEndOfStream());
        Assert.True(setup.Hub.RunReadyWork(1, TimeSpan.FromSeconds(1)));
        Assert.Equal(ErrorCode.ConnectionLoss, setup.Transport.EndReason);
        Assert.Empty(setup.Events);

        if (stop)
            Assert.True(setup.Hub.StopAsync(() => { }).IsCompletedSuccessfully);
        else
            setup.Transport.Disconnect();

        Assert.Equal(["end ConnectionLoss", "shutdown"], setup.Events);
        setup.Hub.RunReadyWork();
        Assert.Equal(2, setup.Events.Count);
    }

    [Fact]
    public void should_finish_shutdown_after_a_throwing_peer_close_handler_at_eof()
    {
        var setup = new CloseSetup();
        var error = new ApplicationException();
        setup.Calculator.OnEnd += _ => throw error;
        setup.Transport.OnShutdown += () => setup.Events.Add("shutdown");
        setup.SendFirstFragment();
        setup.SendLogAndClose();
        Assert.True(setup.Transport.PostEndOfStream());
        Assert.Same(error, Assert.Throws<ApplicationException>(() => setup.Hub.RunReadyWork()));
        setup.Hub.RunReadyWork();
        Assert.Equal(["log", "end Denial", "shutdown"], setup.Events);
        Assert.Equal(ErrorCode.ConnectionLoss, setup.Calculator.CloseReason);
    }

    [Fact]
    public void should_cancel_a_running_request_while_another_channel_blocks_the_end()
    {
        var setup = new CloseSetup();
        var response = new TaskCompletionSource<long>();
        var cancellationCount = 0;
        setup.Handlers.OnAdd = context =>
        {
            context.Cancellation.Register(() => cancellationCount++);
            return new ValueTask<long>(response.Task);
        };
        setup.SendAdd(0);
        setup.Hub.RunReadyWork();
        setup.SendFirstFragment();
        setup.SendAdd(1);
        setup.SendLogAndClose();

        Assert.Equal(1, cancellationCount);
        response.SetResult(3);
        setup.Hub.RunReadyWork();
        Assert.Equal(["add"], setup.Events);
        Assert.Empty(setup.Frames);

        setup.SendLastFragment();
        Assert.Equal(["add", "event", "log", "end Denial"], setup.Events);
        Assert.Equal(["Listen"], setup.Frames);
        Assert.Equal(1, cancellationCount);
    }

    [Fact]
    public void should_stop_the_request_timer_while_another_channel_blocks_the_end()
    {
        var setup = new CloseSetup();
        setup.Handlers.OnSum = _ => new ValueTask<long>(new TaskCompletionSource<long>().Task);
        setup.Send(encoder => encoder.WriteEncodedMessage(Sum.MessageType.Id, 0, []));
        setup.Hub.RunReadyWork();
        setup.Frames.Clear();
        setup.SendFirstFragment();
        setup.SendLogAndClose();
        setup.Hub.RunReadyWork();

        setup.Now = 10_000;
        Assert.False(setup.Hub.RunReadyWork());
        Assert.Empty(setup.Frames);
        setup.SendLastFragment();
        Assert.Equal(["event", "log", "end Denial"], setup.Events);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task should_fail_a_blocked_response_write_before_the_end(bool hasCapacity)
    {
        var setup = new CloseSetup();
        Task? write = null;
        setup.Handlers.OnCount = async writer =>
        {
            await writer.StartAsync(Phase.Active);
            await writer.WriteAsync(1);
            if (!hasCapacity)
            {
                setup.Send(encoder => encoder.WriteCredit(FrameKind.ResponseCredit, 0, 1));
                setup.Peers.Receiver.QueuedBytes = 1 << 24;
            }
            write = writer.WriteAsync(2).AsTask();
            await write;
            return 1;
        };
        setup.Send(encoder =>
            encoder.WriteMessage(
                Count.MessageType.Id,
                0,
                writer => CountCodec.Write(writer, new Count(2))
            )
        );
        setup.Hub.RunReadyWork();
        setup.Frames.Clear();
        Assert.False(write!.IsCompleted);
        setup.SendFirstFragment();
        setup.SendLogAndClose();

        Assert.True(write.IsFaulted);
        Assert.Equal(
            ErrorCode.Denial,
            (await Assert.ThrowsAsync<ChannelException>(() => write)).Code
        );
        setup.Peers.Receiver.QueuedBytes = 0;
        setup.Transport.ResumeWrites();
        setup.Hub.RunReadyWork();
        Assert.Empty(setup.Frames);

        setup.SendLastFragment();
        Assert.Equal(["event", "log", "end Denial"], setup.Events);
        Assert.Equal(["Listen"], setup.Frames);
    }

    [Fact]
    public async Task should_fail_a_blocked_request_write_but_deliver_its_earlier_response()
    {
        var now = 0L;
        var hub = new Hub(() => now);
        var peers = new Peers(hub, new Handlers());
        peers.Connect();
        var caller = peers.Caller;
        caller.Remote = null;
        using var sum = peers.UserChannel.Sum(new Client.Sum(), Token);
        using var pendingSum = peers.UserChannel.Sum(new Client.Sum(), Token);
        await sum.Writer.WriteAsync(1);
        await pendingSum.Writer.WriteAsync(1);
        var writes = new[]
        {
            sum.Writer.WriteAsync(2).AsTask(),
            pendingSum.Writer.WriteAsync(2).AsTask(),
        };
        var mark = caller.Transport.Order.Reserve();
        caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, encoder) =>
                {
                    encoder.WriteSegment(
                        FrameKind.ResponseEnd,
                        0,
                        body => Client.SumCodec.ResponseEndOperations.WriteValue(1L, body)
                    );
                    CloseSetup.WriteClose(encoder);
                }
            )
        );

        Assert.All(writes, write => Assert.True(write.IsFaulted));
        Assert.False(sum.Result.IsCompleted);
        Assert.False(pendingSum.Result.IsCompleted);
        hub.RunReadyWork();
        now = 10_000;
        Assert.False(hub.RunReadyWork());
        caller.Transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Equal(1, await sum.Result);
        Assert.Equal(
            ErrorCode.Denial,
            (await Assert.ThrowsAsync<ChannelException>(() => pendingSum.Result)).Code
        );
        foreach (var write in writes)
            Assert.Equal(
                ErrorCode.Denial,
                (await Assert.ThrowsAsync<ChannelException>(() => write)).Code
            );
    }

    [Fact]
    public void should_skip_a_request_waiting_for_capacity_and_deliver_the_log_after_it()
    {
        var setup = new CloseSetup();
        setup.Peers.Receiver.QueuedBytes = 1 << 24;
        setup.SendAdd(0);
        setup.Hub.RunReadyWork();
        setup.SendLogAndClose();
        setup.Hub.RunReadyWork();
        Assert.Equal(["log", "end Denial"], setup.Events);

        setup.Peers.Receiver.QueuedBytes = 0;
        setup.Transport.ResumeWrites();
        setup.Hub.RunReadyWork();
        Assert.Equal(["log", "end Denial"], setup.Events);
        Assert.DoesNotContain(setup.Frames, frame => frame.Contains("id 0,"));
    }

    [Fact]
    public async Task should_deliver_earlier_responses_before_the_blocked_end()
    {
        var setup = new CloseSetup();
        var confirm = setup.Calculator.ConfirmAsync(new Confirm("first"), Token);
        var pendingConfirm = setup.Calculator.ConfirmAsync(new Confirm("second"), Token);
        setup.Hub.RunReadyWork();
        setup.Frames.Clear();
        setup.Calculator.OnEnd += _ =>
            setup.Events.Add($"{confirm.IsCompletedSuccessfully} {pendingConfirm.IsCompleted}");
        setup.SendFirstFragment();
        setup.Send(encoder =>
        {
            CloseSetup.WriteLog(encoder);
            encoder.WriteSegment(
                FrameKind.ResponseEnd,
                0,
                body => ConfirmCodec.ResponseEndOperations.WriteValue(true, body)
            );
            CloseSetup.WriteClose(encoder);
        });
        setup.Hub.RunReadyWork();
        Assert.Empty(setup.Events);
        Assert.False(confirm.IsCompleted);
        Assert.False(pendingConfirm.IsCompleted);

        setup.SendLastFragment();
        Assert.Equal(["event", "log", "end Denial", "True True"], setup.Events);
        Assert.True(await confirm);
        Assert.Equal(
            ErrorCode.Denial,
            (await Assert.ThrowsAsync<ChannelException>(() => pendingConfirm)).Code
        );
    }

    [Fact]
    public void should_queue_an_open_received_by_a_cancellation_callback_until_the_end()
    {
        var setup = new CloseSetup();
        var cancellationCount = 0;
        setup.Handlers.OnAdd = context =>
        {
            context.Cancellation.Register(() =>
            {
                cancellationCount++;
                setup.SendLogAndClose();
                setup.SendAdd(2);
                setup.SendOpen();
                throw new ApplicationException();
            });
            return new ValueTask<long>(new TaskCompletionSource<long>().Task);
        };
        setup.SendAdd(0);
        setup.SendAdd(1);
        setup.Hub.RunReadyWork();
        setup.SendFirstFragment();
        setup.SendLogAndClose();
        Assert.Equal(2, cancellationCount);
        setup.Hub.RunReadyWork();
        Assert.Equal(["add", "add"], setup.Events);
        Assert.Empty(setup.Frames);

        setup.SendLastFragment();
        Assert.Equal(["add", "add", "event", "log", "end Denial"], setup.Events);
        Assert.NotNull(setup.Calculator.Connection);
        Assert.StartsWith("Ack(", setup.Frames[^1]);
        setup.Handlers.OnAdd = null;
        setup.SendAdd(0);
        setup.Hub.RunReadyWork();
        Assert.StartsWith("ResponseEnd(id 0,", setup.Frames[^1]);
        Assert.Equal(2, cancellationCount);
    }

    [Fact]
    public void should_cancel_every_request_once_if_a_cancellation_callback_closes_the_channel()
    {
        var setup = new CloseSetup();
        var cancellationCount = 0;
        setup.Handlers.OnAdd = context =>
        {
            context.Cancellation.Register(() =>
            {
                setup.Events.Add("cancel");
                cancellationCount++;
                setup.Calculator.Close();
            });
            return new ValueTask<long>(new TaskCompletionSource<long>().Task);
        };
        for (var id = 0u; id < 3; id++)
            setup.SendAdd(id);
        setup.Hub.RunReadyWork();
        setup.Events.Clear();
        setup.SendFirstFragment();
        setup.SendLogAndClose();
        Assert.Equal(3, cancellationCount);
        Assert.Equal(["cancel", "cancel", "cancel", "end ClosedChannel"], setup.Events);

        setup.SendLastFragment();
        Assert.Equal(["event"], setup.Events.Skip(4));
        Assert.DoesNotContain("Listen", setup.Frames);
        Assert.Equal(ErrorCode.ClosedChannel, setup.Calculator.CloseReason);
    }
}
