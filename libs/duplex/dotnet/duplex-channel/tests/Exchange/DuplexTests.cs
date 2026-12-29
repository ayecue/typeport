using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class DuplexTests
{
    [Fact]
    public async Task should_preserve_accepted_items_on_declared_failure_before_the_success_minimum()
    {
        var hub = new Hub();
        var peers = new Peers(hub, new Handlers());
        var provider = new Reverse.Provider(peers.Receiver.Transport);
        _ = new Reverse.Client(peers.Caller.Transport);
        peers.Connect();
        using var call = provider.Start(Token);
        await call.Writer.WriteAsync(7);
        await call.Writer.FinishAsync();
        peers.PumpUntil(() => call.Result.IsCompleted);
        Assert.Equal(Phase.Active, await call.Start);
        Assert.Equal(DivisionFailure.ByZero, (await call.Result).Failure);
        Assert.Equal(7u, (await call.ReadAsync()).Value);
        Assert.False((await call.ReadAsync()).HasValue);
    }

    [Fact]
    public async Task should_run_posted_writes_and_after_await_responses_on_a_dedicated_hub()
    {
        var hub = new Hub();
        var thread = hub.Start();
        var started = new TaskCompletionSource<(IUpload<long, Unit, long>, Task<long>)>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        Peers? peers = null;
        try
        {
            hub.Post(() =>
            {
                var handlers = new Handlers();
                handlers.OnAdd = async context =>
                {
                    await Task.Run(() => { }, context.Cancellation).ConfigureAwait(false);
                    return await context
                        .RespondWith(() => hub.IsCurrent ? 5 : -1)
                        .ConfigureAwait(false);
                };
                peers = new Peers(hub, handlers, new ChannelOptions { StreamWindow = 1 });
                peers.UserChannel.OnAck += _ =>
                    started.SetResult(
                        (
                            peers.UserChannel.Sum(new Sum(), Token),
                            peers.UserChannel.AddAsync(new Add(2, 3), Token)
                        )
                    );
            });
            var (sum, add) = await started.Task.WaitAsync(TimeSpan.FromSeconds(5), Token);
            using (sum)
            {
                Assert.Throws<InvalidOperationException>(() => peers!.UserChannel.Close());
                Assert.Throws<InvalidOperationException>(() =>
                    peers!.UserChannel.Send(new Log("off owner"))
                );
                await sum.Writer.WriteAsync(1);
                await sum.Writer.WriteAsync(2);
                await sum.Writer.FinishAsync();
                Assert.Equal(3, await sum.Result.WaitAsync(TimeSpan.FromSeconds(5), Token));
                Assert.Equal(5, await add.WaitAsync(TimeSpan.FromSeconds(5), Token));
            }
        }
        finally
        {
            await hub.StopAsync(() =>
            {
                peers?.Caller.Transport.Disconnect();
                peers?.Receiver.Transport.Disconnect();
            });
            Assert.True(thread.Join(TimeSpan.FromSeconds(5)));
        }
    }
}
