using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public class ItemWriterTests
{
    [Fact]
    public async Task should_bind_each_response_segment_to_its_own_payload()
    {
        var codec = new RecordingCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var count = peers.UserChannel.Count(new Count(3), Token);
        for (var item = 1u; item <= 3; item++)
        {
            var read = count.ReadAsync().AsTask();
            peers.PumpUntil(() => read.IsCompleted);
            Assert.Equal(item, (await read).Value);
        }
        peers.PumpUntil(() => count.Result.IsCompleted);
        Assert.Equal(6ul, await count.Result);
        Assert.Equal<PayloadOperations>(
            [
                Provider.CountCodec.ResponseStartOperations,
                Provider.CountCodec.ResponseItemOperations,
                Provider.CountCodec.ResponseItemOperations,
                Provider.CountCodec.ResponseItemOperations,
                Provider.CountCodec.ResponseEndOperations,
            ],
            codec.Operations
        );
    }

    [Fact]
    public async Task should_convert_a_repeated_item_once_when_capacity_runs_out()
    {
        var codec = new RecordingCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        await sum.Writer.WriteAsync(1);
        peers.Hub.RunReadyWork();
        codec.OnEncode = () => peers.Caller.QueuedBytes = 1 << 24;
        var write = sum.Writer.WriteAsync(2).AsTask();
        peers.Hub.RunReadyWork();
        Assert.False(write.IsCompleted);
        codec.OnEncode = null;
        peers.Caller.QueuedBytes = 0;
        peers.Caller.Transport.ResumeWrites();
        peers.PumpUntil(() => write.IsCompleted);
        await write;
        Assert.Equal<PayloadOperations>(
            [SumCodec.MessageItemOperations, SumCodec.MessageItemOperations],
            codec.Operations
        );
        await sum.Writer.FinishAsync();
        peers.PumpUntil(() => sum.Result.IsCompleted);
        Assert.Equal(3, await sum.Result);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_validate_every_repeated_item(bool custom)
    {
        var codec = custom ? new RecordingCodec() : null;
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        for (var item = 0; item < 1000; item++)
        {
            var write = sum.Writer.WriteAsync(item).AsTask();
            peers.PumpUntil(() => write.IsCompleted);
            await write;
        }
        var excess = sum.Writer.WriteAsync(1000).AsTask();
        peers.PumpUntil(() => excess.IsCompleted);
        var error = await Assert.ThrowsAsync<ChannelException>(() => excess);
        Assert.Equal(Requirement.MaxLength, error.Violation?.Requirement);
        if (codec != null)
            Assert.Equal(1000, codec.Operations.Count);
    }

    [Fact]
    public async Task should_resume_on_hub_after_credit_wait_and_respect_configure_await_false()
    {
        var hub = new Hub();
        const uint total = 24;
        var suspended = false;
        var onHubAfterWait = new List<bool>();
        var handlers = new Handlers
        {
            OnCount = async writer =>
            {
                await writer.StartAsync(Provider.Phase.Active);
                var sum = 0ul;
                for (var value = 1u; value <= total; value++)
                {
                    var write = writer.WriteAsync(value);
                    if (!write.IsCompleted)
                        suspended = true;
                    await write;
                    onHubAfterWait.Add(hub.IsCurrent);
                    sum += value;
                }
                return sum;
            },
        };
        var peers = await ConnectWindowedAsync(hub, handlers, 4);
        try
        {
            IDownload<Phase, uint, ulong> download = null!;
            await ShutdownSetup.RunAsync(
                hub,
                isDedicated: true,
                () => download = peers.UserChannel.Count(new Count(total), Token)
            );
            using (download)
            {
                await download.Start.WaitAsync(ShutdownSetup.WaitLimit, Token);
                var sum = 0ul;
                while (true)
                {
                    var item = await download
                        .ReadAsync()
                        .AsTask()
                        .WaitAsync(ShutdownSetup.WaitLimit, Token);
                    if (!item.HasValue)
                        break;
                    Assert.False(hub.IsCurrent);
                    sum += item.Value;
                }
                var expected = (ulong)total * (total + 1) / 2;
                Assert.Equal(expected, sum);
                Assert.Equal(
                    expected,
                    await download.Result.WaitAsync(ShutdownSetup.WaitLimit, Token)
                );
            }
            Assert.True(suspended);
            Assert.Equal((int)total, onHubAfterWait.Count);
            Assert.All(onHubAfterWait, isHub => Assert.True(isHub));

            // ConfigureAwait(false) must opt out of hub resumption when waiting for credit.
            var optOutSuspended = false;
            var resumedOnHub = true;
            handlers.OnCount = async writer =>
            {
                await writer.StartAsync(Provider.Phase.Active);
                var sum = 0ul;
                for (var value = 1u; value <= total; value++)
                {
                    var write = writer.WriteAsync(value);
                    if (!write.IsCompleted)
                        optOutSuspended = true;
                    await write.ConfigureAwait(false);
                    sum += value;
                }
                resumedOnHub = hub.IsCurrent;
                return sum;
            };
            IDownload<Phase, uint, ulong> optOut = null!;
            await ShutdownSetup.RunAsync(
                hub,
                isDedicated: true,
                () => optOut = peers.UserChannel.Count(new Count(total), Token)
            );
            using (optOut)
            {
                await optOut.Start.WaitAsync(ShutdownSetup.WaitLimit, Token);
                while (
                    (
                        await optOut.ReadAsync().AsTask().WaitAsync(ShutdownSetup.WaitLimit, Token)
                    ).HasValue
                ) { }
                Assert.Equal(
                    (ulong)total * (total + 1) / 2,
                    await optOut.Result.WaitAsync(ShutdownSetup.WaitLimit, Token)
                );
            }
            Assert.True(optOutSuspended);
            Assert.False(resumedOnHub);
        }
        finally
        {
            await hub.StopAsync(() => { }).WaitAsync(ShutdownSetup.WaitLimit, Token);
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_wake_a_handler_waiting_for_credit_on_cancel_or_hub_stop(bool stopHub)
    {
        var hub = new Hub();
        var waiting = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var handlerDone = new TaskCompletionSource<Exception?>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        var handlers = new Handlers
        {
            OnCount = async writer =>
            {
                try
                {
                    await writer.StartAsync(Provider.Phase.Active);
                    for (var value = 1u; value <= 24; value++)
                    {
                        var write = writer.WriteAsync(value);
                        if (!write.IsCompleted)
                            waiting.TrySetResult();
                        await write;
                    }
                    handlerDone.TrySetResult(null);
                    return 0ul;
                }
                catch (Exception error)
                {
                    handlerDone.TrySetResult(error);
                    throw;
                }
            },
        };
        var peers = await ConnectWindowedAsync(hub, handlers, 4);
        try
        {
            using var cancel = new CancellationTokenSource();
            IDownload<Phase, uint, ulong> download = null!;
            await ShutdownSetup.RunAsync(
                hub,
                isDedicated: true,
                () => download = peers.UserChannel.Count(new Count(24), cancel.Token)
            );
            await waiting.Task.WaitAsync(ShutdownSetup.WaitLimit, Token);

            if (stopHub)
                await hub.StopAsync(() => { }).WaitAsync(ShutdownSetup.WaitLimit, Token);
            else
                cancel.Cancel();

            var error = await handlerDone.Task.WaitAsync(ShutdownSetup.WaitLimit, Token);
            Assert.True(
                error is ChannelException or OperationCanceledException,
                $"Expected channel end or cancellation, got {error?.GetType().Name ?? "null"}"
            );
            download.Dispose();
        }
        finally
        {
            if (!stopHub)
                await hub.StopAsync(() => { }).WaitAsync(ShutdownSetup.WaitLimit, Token);
        }
    }

    [Fact]
    public async Task should_write_all_items_packed_across_credit_windows()
    {
        var hub = new Hub();
        var handlers = new Handlers
        {
            OnCount = async writer =>
            {
                await writer.StartAsync(Provider.Phase.Active);
                var values = Enumerable.Range(1, 40).Select(static value => (uint)value);
                await writer.WriteAllAsync(values);
                return 820UL;
            },
        };
        try
        {
            var peers = await ConnectWindowedAsync(hub, handlers, streamWindow: 8);
            IDownload<Phase, uint, ulong> download = null!;
            await ShutdownSetup.RunAsync(
                hub,
                isDedicated: true,
                () => download = peers.UserChannel.Count(new Count(40))
            );
            Assert.Equal(
                Phase.Active,
                await download.Start.WaitAsync(ShutdownSetup.WaitLimit, Token)
            );
            var received = new List<uint>();
            while (true)
            {
                var item = await download
                    .ReadAsync()
                    .AsTask()
                    .WaitAsync(ShutdownSetup.WaitLimit, Token);
                if (!item.HasValue)
                    break;
                received.Add(item.Value);
            }
            Assert.Equal(Enumerable.Range(1, 40).Select(static value => (uint)value), received);
            Assert.Equal(820UL, await download.Result.WaitAsync(ShutdownSetup.WaitLimit, Token));
        }
        finally
        {
            await hub.StopAsync(() => { }).WaitAsync(ShutdownSetup.WaitLimit, Token);
        }
    }

    [Theory]
    [InlineData(new byte[] { 18 | 0x80, 0, 0, 0 })] // count = 0
    [InlineData(new byte[] { 18 | 0x80, 0, 1, 0, 5, 1, 2 })] // truncated item body
    [InlineData(new byte[] { 18 | 0x80, 0, 1, 0, 1, 42, 99 })] // trailing byte
    [InlineData(new byte[] { 19 | 0x80, 0, 0, 0 })] // MessageItems count = 0
    public void should_reject_malformed_packed_item_frames(byte[] slice)
    {
        Assert.Throws<Typeport.Typecast.Binary.Errors.DecodeException>(() =>
        {
            var reader = new FrameReader(slice, 0, slice.Length);
            _ = reader.ReadNext();
        });
    }

    private static async Task<Peers> ConnectWindowedAsync(
        Hub hub,
        Handlers handlers,
        uint streamWindow
    )
    {
        hub.Start();
        var connected = new TaskCompletionSource<Peers>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        hub.Post(() =>
        {
            var peers = new Peers(
                hub,
                handlers,
                new ChannelOptions { StreamWindow = streamWindow }
            );
            peers.UserChannel.OnAck += _ => connected.SetResult(peers);
        });
        return await connected.Task.WaitAsync(ShutdownSetup.WaitLimit, Token);
    }
}
