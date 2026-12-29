using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class PressureTests
{
    [Fact]
    public void should_escape_simultaneous_pressure_only_at_a_ready_unary_head()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers);
        peers.Connect();
        var driver = peers.Receiver;
        driver.Remote = null;
        driver.QueuedBytes = 1 << 24;
        var mark = driver.Transport.Order.Reserve();
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, frames) =>
                {
                    frames.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("before"))
                    );
                    for (uint id = 0; id < 4097; id++)
                        frames.WriteMessage(
                            Add.MessageType.Id,
                            id,
                            body => AddCodec.Write(body, new Add(2, 3))
                        );
                }
            )
        );
        Assert.Empty(driver.Reads);
        driver.Transport.Order.Release(mark);
        peers.Hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Reads);
        Assert.Equal(["before"], handlers.Events);
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.Equal(1024, handlers.Events.Count);
        Assert.Equal(4097, driver.Frames.Count);
        Assert.StartsWith("Failure(id 0, Overload", driver.Frames[0]);
        Assert.StartsWith("Failure(id 3073, Overload", driver.Frames[3073]);
        Assert.StartsWith("ResponseEnd(id 3074,", driver.Frames[3074]);
    }

    [Fact]
    public async Task should_admit_respond_with_once_on_the_owner_after_capacity_returns()
    {
        var handlers = new Handlers();
        var hub = new Hub();
        var peers = new Peers(hub, handlers);
        peers.Connect();
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var posted = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var builds = 0;
        handlers.OnAdd = async context =>
        {
            await release.Task.ConfigureAwait(false);
            var response = context.RespondWith(() =>
            {
                Assert.True(hub.IsCurrent);
                builds++;
                return 42;
            });
            posted.SetResult();
            return await response.ConfigureAwait(false);
        };
        var result = peers.UserChannel.AddAsync(new Add(2, 3), Token);
        hub.RunReadyWork();
        peers.Receiver.QueuedBytes = 1 << 24;
        release.SetResult();
        peers.PumpUntil(() => posted.Task.IsCompleted);
        hub.RunReadyWork();
        Assert.Equal(0, builds);
        Assert.False(result.IsCompleted);
        peers.Receiver.QueuedBytes = 0;
        peers.Receiver.Transport.ResumeWrites();
        peers.PumpUntil(() => result.IsCompleted);
        Assert.Equal(1, builds);
        Assert.Equal(42, await result);
    }

    [Fact]
    public async Task should_release_a_capacity_wait_on_disposal()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        peers.Caller.QueuedBytes = 1 << 24;
        var blocked = sum.Writer.WriteAsync(7).AsTask();
        Assert.False(blocked.IsCompleted);
        sum.Dispose();
        peers.Caller.QueuedBytes = 0;
        peers.Caller.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.DoesNotContain(peers.Caller.Frames, frame => frame.StartsWith("MessageItem("));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => blocked);
    }
}
