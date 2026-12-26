using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;
using static Typeport.Duplex.Tests.Exchange.ShutdownSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class ShutdownTests
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task should_settle_every_wait_on_a_silent_peer(bool isDedicated, bool hasFinal)
    {
        var hub = new Hub(() => 0);
        var peers = await ConnectAsync(hub, isDedicated);
        using var cancel = new CancellationTokenSource();
        Task<long> add = null!;
        Task<long> cancelledAdd = null!;
        IUpload<long, Unit, long> sum = null!;
        IUpload<long, Unit, long> disposedSum = null!;
        IDownload<Phase, uint, ulong> count = null!;
        var waits = new List<Task>();
        await RunAsync(
            hub,
            isDedicated,
            () =>
            {
                peers.Caller.Remote = null;
                add = peers.UserChannel.AddAsync(new Add(1, 2), Token);
                cancelledAdd = peers.UserChannel.AddAsync(new Add(1, 2), cancel.Token);
                sum = peers.UserChannel.Sum(new Sum(), Token);
                disposedSum = peers.UserChannel.Sum(new Sum(), Token);
                count = peers.UserChannel.Count(new Count(2), Token);
                Assert.True(sum.Writer.WriteAsync(1).IsCompletedSuccessfully);
                waits.Add(sum.Writer.WriteAsync(2).AsTask());
                waits.Add(count.ReadAsync().AsTask());
            }
        );
        waits.AddRange([add, cancelledAdd, sum.Result, disposedSum.Result]);
        waits.AddRange([count.Start, count.Result]);

        var stop = Task.CompletedTask;
        var wasSettledBeforeFinal = false;
        if (hasFinal)
            stop = hub.StopAsync(() => wasSettledBeforeFinal = add.IsCompleted);
        else
            hub.Stop();
        RunOnWorker(() =>
        {
            cancel.Cancel();
            disposedSum.Dispose();
            waits.Add(disposedSum.Writer.WriteAsync(1).AsTask());
        });
        if (!isDedicated)
            hub.RunReadyWork();
        await stop.WaitAsync(WaitLimit, Token);

        foreach (var wait in waits)
            await VerifyEndAsync(wait);
        Assert.False(wasSettledBeforeFinal);
        Assert.Equal(
            ErrorCode.ClosedChannel,
            (await Assert.ThrowsAsync<ChannelException>(() => add)).Code
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_refuse_stream_operations_after_the_stop(bool isDedicated)
    {
        var hub = new Hub(() => 0);
        var peers = await ConnectAsync(hub, isDedicated);
        IUpload<long, Unit, long> written = null!;
        IUpload<long, Unit, long> finished = null!;
        IDownload<Phase, uint, ulong> count = null!;
        await RunAsync(
            hub,
            isDedicated,
            () =>
            {
                peers.Caller.Remote = null;
                written = peers.UserChannel.Sum(new Sum(), Token);
                finished = peers.UserChannel.Sum(new Sum(), Token);
                count = peers.UserChannel.Count(new Count(2), Token);
            }
        );
        hub.Stop();
        var operations = new List<Task>();
        RunOnWorker(() =>
        {
            operations.Add(written.Writer.WriteAsync(1).AsTask());
            operations.Add(finished.Writer.FinishAsync().AsTask());
            operations.Add(count.ReadAsync().AsTask());
        });
        if (!isDedicated)
            hub.RunReadyWork();
        foreach (var operation in operations)
        {
            var error = await Assert.ThrowsAsync<ChannelException>(() =>
                operation.WaitAsync(WaitLimit, Token)
            );
            Assert.Equal(ErrorCode.ClosedChannel, error.Code);
        }
        await VerifyEndAsync(written.Result);
        await VerifyEndAsync(finished.Result);
        await VerifyEndAsync(count.Result);
    }

    [Fact]
    public async Task should_cancel_a_call_disposed_while_the_hub_stops()
    {
        var hub = new Hub(() => 0);
        var peers = await ConnectAsync(hub, false);
        peers.Caller.Remote = null;
        using var cancel = new CancellationTokenSource();
        var add = peers.UserChannel.AddAsync(new Add(1, 2), cancel.Token);
        hub.RunReadyWork();
        hub.Stop();
        RunOnWorker(cancel.Cancel);
        Assert.False(add.IsCompleted);
        hub.RunReadyWork();
        Assert.True(add.IsCanceled);
        Assert.Contains("Cancel(id 0)", peers.Caller.Frames);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task should_send_the_response_of_a_handler_that_finishes_while_the_hub_stops(
        bool succeeds
    )
    {
        var hub = new Hub(() => 0);
        var handlers = new Handlers();
        var release = new TaskCompletionSource<long>();
        var cancellation = CancellationToken.None;
        handlers.OnAdd = async context =>
        {
            cancellation = context.Cancellation;
            return await release.Task.ConfigureAwait(false);
        };
        var peers = await ConnectAsync(hub, false, handlers);
        var add = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        hub.RunReadyWork();
        hub.Stop();
        RunOnWorker(() =>
        {
            if (succeeds)
                release.SetResult(7);
            else
                release.SetException(new ApplicationException());
        });
        hub.RunReadyWork();
        Assert.Single(peers.Receiver.Frames);
        if (succeeds)
            Assert.Equal(7, await add.WaitAsync(WaitLimit, Token));
        else
            Assert.Equal(
                ErrorCode.HandlerFailure,
                (await Assert.ThrowsAsync<ChannelException>(() => add)).Code
            );
        Assert.Equal(!succeeds, cancellation.IsCancellationRequested);
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task should_cancel_a_running_handler_on_the_owner(bool isDedicated, bool hasFinal)
    {
        var hub = new Hub(() => 0);
        var handlers = new Handlers();
        var entered = new TaskCompletionSource<IRequestContext<long>>();
        var release = new TaskCompletionSource<long>();
        handlers.OnAdd = context =>
        {
            entered.SetResult(context);
            return new ValueTask<long>(release.Task);
        };
        var peers = await ConnectAsync(hub, isDedicated, handlers);
        Task<long> add = null!;
        await RunAsync(
            hub,
            isDedicated,
            () => add = peers.UserChannel.AddAsync(new Add(1, 2), Token)
        );
        var context = await entered.Task.WaitAsync(WaitLimit, Token);
        var isOwner = false;
        context.Cancellation.Register(() => isOwner = hub.IsCurrent);

        var stop = Task.CompletedTask;
        if (hasFinal)
            stop = hub.StopAsync(() => { });
        else
            hub.Stop();
        if (!isDedicated)
            hub.RunReadyWork();
        await stop.WaitAsync(WaitLimit, Token);

        await VerifyEndAsync(add);
        Assert.True(
            SpinWait.SpinUntil(() => context.Cancellation.IsCancellationRequested, WaitLimit)
        );
        Assert.True(SpinWait.SpinUntil(() => isOwner, WaitLimit));
        Task response = null!;
        RunOnWorker(() =>
        {
            release.SetResult(1);
            response = context.RespondWith(() => 1).AsTask();
        });
        await VerifyEndAsync(response);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_finish_accepted_reads_of_an_ended_stream(bool isDedicated)
    {
        var hub = new Hub(() => 0);
        var peers = await ConnectAsync(hub, isDedicated);
        IDownload<Phase, uint, ulong> buffered = null!;
        IDownload<Phase, uint, ulong> empty = null!;
        await RunAsync(
            hub,
            isDedicated,
            () =>
            {
                buffered = peers.UserChannel.Count(new Count(1), Token);
                empty = peers.UserChannel.Count(new Count(0), Token);
            }
        );
        if (!isDedicated)
            peers.PumpUntil(() => buffered.Result.IsCompleted && empty.Result.IsCompleted);
        await buffered.Result.WaitAsync(WaitLimit, Token);
        await empty.Result.WaitAsync(WaitLimit, Token);

        using var release = new ManualResetEventSlim();
        if (isDedicated)
            hub.Post(() => release.Wait(WaitLimit));
        Task<StreamItem<uint>> item = null!;
        Task<StreamItem<uint>> end = null!;
        RunOnWorker(() =>
        {
            item = buffered.ReadAsync().AsTask();
            end = empty.ReadAsync().AsTask();
        });
        Assert.False(item.IsCompleted);
        var stop = hub.StopAsync(() => { });
        release.Set();
        await stop.WaitAsync(WaitLimit, Token);

        Assert.Equal(1u, (await item.WaitAsync(WaitLimit, Token)).Value);
        Assert.False((await end.WaitAsync(WaitLimit, Token)).HasValue);
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task should_settle_operations_accepted_after_their_call_ended(
        bool isCancelled,
        bool hasFinal
    )
    {
        var hub = new Hub(() => 0);
        var peers = await ConnectAsync(hub, false);
        var user = peers.UserChannel;
        var written = user.Sum(new Sum(), Token);
        var finished = user.Sum(new Sum(), Token);
        var count = user.Count(new Count(0), Token);
        hub.RunReadyWork();
        if (isCancelled)
        {
            written.Dispose();
            finished.Dispose();
            count.Dispose();
        }
        else
        {
            Assert.True(written.Writer.FinishAsync().IsCompletedSuccessfully);
            Assert.True(finished.Writer.FinishAsync().IsCompletedSuccessfully);
        }
        peers.PumpUntil(() => written.Result.IsCompleted && finished.Result.IsCompleted);

        Task write = null!;
        Task finish = null!;
        Task<StreamItem<uint>> read = null!;
        RunOnWorker(() =>
        {
            write = written.Writer.WriteAsync(1).AsTask();
            finish = finished.Writer.FinishAsync().AsTask();
            read = count.ReadAsync().AsTask();
        });
        Assert.False(write.IsCompleted || finish.IsCompleted || read.IsCompleted);
        if (hasFinal)
            await hub.StopAsync(() => { });
        else
        {
            hub.Stop();
            hub.RunReadyWork();
        }

        await VerifyEndAsync(write);
        await VerifyEndAsync(finish);
        Assert.IsNotType<TimeoutException>(
            await Record.ExceptionAsync(() => read.WaitAsync(WaitLimit, Token))
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_close_queued_and_later_calls(bool hasFinal)
    {
        var hub = new Hub(() => 0);
        var peers = new Peers(hub, new Handlers());
        peers.Caller.Remote = null;
        var queued = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        var write = sum.Writer.WriteAsync(1).AsTask();
        if (hasFinal)
            await hub.StopAsync(() => { });
        else
            hub.Stop();
        hub.RunReadyWork();
        var later = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        using var laterSum = peers.UserChannel.Sum(new Sum(), Token);
        var laterWrite = laterSum.Writer.WriteAsync(1).AsTask();

        await VerifyEndAsync(queued);
        await VerifyEndAsync(write);
        await VerifyEndAsync(sum.Result);
        Assert.Equal(
            ErrorCode.ClosedChannel,
            (
                await Assert.ThrowsAsync<ChannelException>(() => later.WaitAsync(WaitLimit, Token))
            ).Code
        );
        await VerifyEndAsync(laterWrite);
        await VerifyEndAsync(laterSum.Result);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_tolerate_reentry_from_a_handler_cancellation(bool hasFinal)
    {
        var hub = new Hub(() => 0);
        var handlers = new Handlers();
        Peers peers = null!;
        var calls = new List<Task>();
        handlers.OnAdd = context =>
        {
            context.Cancellation.Register(() =>
            {
                calls.Add(peers.UserChannel.AddAsync(new Add(3, 4), Token));
                peers.Calculator.Close();
                peers.UserChannel.Close();
                peers.Receiver.Transport.Disconnect();
            });
            return new ValueTask<long>(new TaskCompletionSource<long>().Task);
        };
        peers = await ConnectAsync(hub, false, handlers);
        calls.Add(peers.UserChannel.AddAsync(new Add(1, 2), Token));
        calls.Add(peers.UserChannel.AddAsync(new Add(1, 2), Token));
        hub.RunReadyWork();
        if (hasFinal)
            await hub.StopAsync(() => { });
        else
            hub.Stop();
        hub.RunReadyWork();
        Assert.False(hub.RunReadyWork());
        Assert.Equal(4, calls.Count);
        foreach (var call in calls)
            await VerifyEndAsync(call);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_settle_operations_that_race_the_stop(bool hasFinal)
    {
        for (var round = 0; round < 200; round++)
        {
            var hub = new Hub(() => 0);
            var peers = await ConnectAsync(hub, true);
            IUpload<long, Unit, long> sum = null!;
            IDownload<Phase, uint, ulong> count = null!;
            await RunAsync(
                hub,
                true,
                () =>
                {
                    sum = peers.UserChannel.Sum(new Sum(), Token);
                    count = peers.UserChannel.Count(new Count(1000), Token);
                }
            );
            var write = Task.Run(
                async () =>
                {
                    while (true)
                        await sum.Writer.WriteAsync(1).ConfigureAwait(false);
                },
                Token
            );
            var read = Task.Run(
                async () =>
                {
                    while (true)
                        await count.ReadAsync().ConfigureAwait(false);
                },
                Token
            );
            await count.Start.WaitAsync(WaitLimit, Token);
            var stop = Task.CompletedTask;
            if (hasFinal)
                stop = hub.StopAsync(() => { });
            else
                hub.Stop();
            sum.Dispose();
            await stop.WaitAsync(WaitLimit, Token);
            await VerifyEndAsync(write);
            await VerifyEndAsync(read);
            // Either can win the race against the stop.
            foreach (var result in new Task[] { sum.Result, count.Result })
                Assert.IsNotType<TimeoutException>(
                    await Record.ExceptionAsync(() => result.WaitAsync(WaitLimit, Token))
                );
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_ignore_requests_received_during_exchange_shutdown(bool hasFinal)
    {
        var hub = new Hub(() => 0);
        var handlers = new Handlers();
        var peers = new Peers(hub, handlers, observer: ChannelMetricsCollector.Instance);
        peers.Connect();
        var received = new List<IRequestContext<long>>();
        var batch = TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            peers.Calculator.Connection!.Value,
            (_, frames) =>
            {
                for (uint id = 50; id < 52; id++)
                    frames.WriteMessage(
                        Add.MessageType.Id,
                        id,
                        writer => AddCodec.Write(writer, new Add(3, 4))
                    );
            }
        );
        handlers.OnAdd = context =>
        {
            received.Add(context);
            context.Cancellation.Register(() => peers.Receiver.Transport.Receive(batch));
            return new ValueTask<long>(new TaskCompletionSource<long>().Task);
        };
        var first = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        var second = peers.UserChannel.AddAsync(new Add(3, 4), Token);
        hub.RunReadyWork();
        Assert.Equal(2, received.Count);
        Assert.Equal(2, MonitorSetup.ReadDetailed(peers.Calculator).Gauges!.Value.InboundRequests);

        if (hasFinal)
            await hub.StopAsync(() => { }).WaitAsync(WaitLimit, Token);
        else
        {
            hub.Stop();
            hub.RunReadyWork();
        }

        Assert.Equal(2, received.Count);
        Assert.All(received, request => Assert.True(request.Cancellation.IsCancellationRequested));
        Assert.True(first.IsCompleted && second.IsCompleted);
        Assert.Equal(0, MonitorSetup.ReadDetailed(peers.Calculator).Gauges!.Value.InboundRequests);
    }

    [Fact]
    public async Task should_refuse_a_response_from_a_worker_after_shutdown()
    {
        var hub = new Hub(() => 0);
        IRequestContext<long> context = null!;
        var handlers = new Handlers
        {
            OnAdd = request =>
            {
                context = request;
                return new ValueTask<long>(new TaskCompletionSource<long>().Task);
            },
        };
        var peers = new Peers(hub, handlers);
        peers.Connect();
        var call = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        hub.RunReadyWork();
        Assert.NotNull(context);

        await hub.StopAsync(() => { }).WaitAsync(WaitLimit, Token);
        ValueTask<long> response = default;
        RunOnWorker(() => response = context.RespondWith(() => 9));
        var error = await Record.ExceptionAsync(() =>
            response.AsTask().WaitAsync(WaitLimit, Token)
        );
        Assert.Equal(ErrorCode.ClosedChannel, Assert.IsType<ChannelException>(error).Code);
        Assert.True(call.IsCompleted);
    }

    [Fact]
    public void should_not_retain_an_abandoned_channel_after_its_calls_end()
    {
        var hub = new Hub(() => 0);
        var channel = AbandonChannel(hub);
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        Assert.False(channel.IsAlive);
        GC.KeepAlive(hub);
    }
}
