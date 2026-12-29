using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public sealed class OrderedStrategyTests
{
    private sealed class FifoOrderedStrategyFactory(int fragmentSize) : IOrderedStrategyFactory
    {
        public int Created { get; private set; }

        public IOrderedStrategy Create()
        {
            Created++;
            return new FifoSingleFrameStrategy(fragmentSize);
        }
    }

    private sealed class FifoSingleFrameStrategy(int fragmentSize) : IOrderedStrategy
    {
        private readonly List<int> active = [];

        public int TargetBytes => fragmentSize;

        public int GetFlushThreshold(int pendingBytes) => fragmentSize;

        public void Begin(IReadOnlyList<int> ready, IOrderedQueues queues)
        {
            active.Clear();
            foreach (var index in ready)
            {
                if (queues.HasRuns(index))
                    active.Add(index);
            }
        }

        public bool Plan(IOrderedQueues queues, List<OutboxGrant> grants)
        {
            grants.Clear();
            foreach (var index in active)
            {
                if (!queues.HasRuns(index))
                    continue;
                grants.Add(OutboxGrant.SingleFrame(index, fragmentSize));
                return true;
            }
            return false;
        }

        public void Exclude(int outbox) => active.Remove(outbox);

        public void Commit(IOrderedQueues queues) => active.RemoveAll(i => !queues.HasRuns(i));

        public void Reset() => active.Clear();
    }

    [Fact]
    public async Task should_run_requests_fragmentation_and_streams_with_a_custom_ordered_strategy()
    {
        var factory = new FifoOrderedStrategyFactory(fragmentSize: 128);
        var transportOptions = new TransportOptions(orderedStrategy: factory);
        var handlers = new Handlers();
        var peers = new Peers(
            new Hub(),
            handlers,
            new ChannelOptions { WithoutHealthCheck = true, StreamWindow = 2 },
            monitoring: transportOptions
        );

        Assert.Equal(2, factory.Created);
        peers.Connect();

        var largeText = new string('x', 600);
        peers.UserChannel.Send(new Log(largeText));

        var add = peers.UserChannel.AddAsync(new Add(19, 23), Token);
        var reverse = peers.Calculator.ConfirmAsync(new Provider.Confirm("continue?"), Token);

        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        using var count = peers.UserChannel.Count(new Count(5), Token);
        var produce = Task.Run(
            async () =>
            {
                for (var i = 1; i <= 5; i++)
                    await sum.Writer.WriteAsync(i).ConfigureAwait(false);
                await sum.Writer.FinishAsync().ConfigureAwait(false);
            },
            TestContext.Current.CancellationToken
        );
        var consume = Task.Run(
            async () =>
            {
                var items = new List<uint>();
                while (await count.ReadAsync().ConfigureAwait(false) is { HasValue: true } item)
                    items.Add(item.Value);
                return items;
            },
            TestContext.Current.CancellationToken
        );

        peers.PumpUntil(() =>
            add.IsCompleted
            && reverse.IsCompleted
            && consume.IsCompleted
            && produce.IsCompleted
            && sum.Result.IsCompleted
        );

        await produce;
        Assert.Equal(42, await add);
        Assert.True(await reverse);
        Assert.Equal(15, await sum.Result);
        Assert.Equal([1u, 2u, 3u, 4u, 5u], await consume);
        Assert.Contains(largeText, handlers.Events);
    }
}
