using System.Text.Json.Nodes;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public class EgressTest
{
    [Fact]
    public void should_preserve_each_connection_when_reusing_an_outbox()
    {
        var egress = new Egress();
        var reader = new TestFrames.Reader();
        var connections = new List<uint>();
        foreach (var connection in new uint[] { 10, 10, 20, 10 })
        {
            var route = new SliceRoute(Role.Provider, 17, connection);
            egress.Begin(route, 0, 100).WriteControl(new Control(FrameKind.Ping));
            Assert.True(egress.CommitFrame());
            egress.Flush(batch => connections.Add(Assert.Single(reader.Read(batch)).Connection));
            Assert.True(egress.IsEmpty);
        }
        Assert.Equal([10u, 10u, 20u, 10u], connections);
    }

    [Fact]
    public void should_reuse_a_route_after_rejecting_an_oversize_frame()
    {
        var egress = new Egress();
        var route = new SliceRoute(Role.Provider, 17, 1);
        egress.Begin(route, 0, 1).WriteEncodedMessage(1, null, [1]);
        var error = Assert.Throws<ChannelException>(() => egress.CommitFrame());
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.False(egress.IsEncoding());
        Assert.True(egress.IsEmpty);
        egress.Begin(route, 0, 100).WriteEncodedMessage(1, null, [2]);
        Assert.True(egress.CommitFrame());
        var batches = new List<byte[]>();
        egress.Flush(batches.Add);
        Assert.Equal(new byte[] { 2 }, Assert.Single(PayloadReader.Read(batches)));
    }

    [Fact]
    public void should_discard_cleared_and_cancelled_frames_on_the_same_route()
    {
        var egress = new Egress();
        var route = new SliceRoute(Role.Provider, 17, 1);
        egress.Begin(route, 0, 100).WriteEncodedMessage(1, null, [1]);
        egress.Clear();
        egress.Begin(route, 0, 100).WriteEncodedMessage(1, null, [2]);
        egress.CancelFrame();
        Assert.False(egress.CommitFrame());

        egress.Begin(route, 0, 100).WriteEncodedMessage(1, null, [3]);
        Assert.True(egress.CommitFrame());
        egress.CancelFrame();
        var batches = new List<byte[]>();
        egress.Flush(batches.Add);
        Assert.Equal(new byte[] { 3 }, Assert.Single(PayloadReader.Read(batches)));
        Assert.True(egress.IsEmpty);
    }

    [Fact]
    public void should_not_resubmit_an_empty_outbox_after_a_driver_exception()
    {
        var egress = new Egress();
        var route = new SliceRoute(Role.Provider, 17, 1);
        var encoder = egress.Begin(route, 0, long.MaxValue);
        encoder.WriteControl(new Control(FrameKind.Ping));
        Assert.True(egress.CommitFrame());
        Assert.Throws<ChannelException>(() =>
            egress.Flush(_ => throw ChannelException.CreateRejection(ErrorCode.Overload))
        );
        Assert.True(egress.IsEmpty);
        egress.Flush(_ => Assert.Fail("empty batch after failed submission"));
    }

    [Fact]
    public void should_not_charge_a_frame_after_the_transport_clears_its_outbox()
    {
        var egress = new Egress();
        var route = new SliceRoute(Role.Provider, 17, 1);
        var encoder = egress.Begin(route, 0, long.MaxValue);
        encoder.WriteMessage(
            1,
            null,
            writer =>
            {
                writer.WriteByte(1);
                egress.Clear();
                writer.WriteByte(2);
            }
        );
        Assert.False(egress.CommitFrame());
        Assert.Equal(0, egress.PendingBytes);
        egress.Flush(_ => Assert.Fail("dead outbox was submitted"));
    }

    [Fact]
    public void should_match_the_common_batch_trace()
    {
        var path = Path.Combine(Scenario.Fixtures, "batches.json");
        var turns = JsonNode.Parse(File.ReadAllText(path))!["common"]!.AsArray();
        var egress = new Egress();

        foreach (var turn in turns)
        {
            foreach (var send in turn!["sends"]!.AsArray())
            {
                var channel = send!["channel"]!.GetValue<uint>();
                var route = new SliceRoute(
                    Role.Client,
                    channel,
                    send["connection"]!.GetValue<uint>()
                );
                var bytes = new byte[send["size"]!.GetValue<int>()];
                egress.Begin(route, 0, long.MaxValue).WriteEncodedMessage(channel, null, bytes);
                Assert.True(egress.CommitFrame());
            }

            var actual = new List<byte[]>();
            egress.Flush(actual.Add);
            var referenceBatches = turn["batches"]!.AsArray();
            Assert.Equal(referenceBatches.Count, actual.Count);
            for (var index = 0; index < actual.Count; index++)
            {
                var bytes = new List<byte>();
                foreach (var part in referenceBatches[index]!.AsArray())
                {
                    bytes.AddRange(
                        part!.AsValue().TryGetValue<int>(out var count)
                            ? new byte[count]
                            : Convert.FromHexString(part.GetValue<string>())
                    );
                }
                Assert.Equal(bytes.ToArray(), actual[index]);
            }
        }
        Assert.True(egress.IsEmpty);
    }

    [Fact]
    public void should_compact_complete_frames_and_a_fragment()
    {
        var egress = new Egress();
        var payloads = new[]
        {
            Enumerable.Repeat((byte)1, 40_000).ToArray(),
            Enumerable.Repeat((byte)2, 40_000).ToArray(),
            Enumerable.Repeat((byte)3, 40_000).ToArray(),
            Enumerable.Repeat((byte)4, 120_000).ToArray(),
        };
        var route = new SliceRoute(Role.Client, 1, 0);

        foreach (var payload in payloads)
        {
            egress.Begin(route, 0, long.MaxValue).WriteEncodedMessage(0, null, payload);
            Assert.True(egress.CommitFrame());
        }

        var batches = new List<byte[]>();
        for (var count = 0; !egress.IsEmpty && count < 10; count++)
        {
            egress.Flush(batches.Add);
        }

        Assert.True(egress.IsEmpty);
        Assert.Equal(payloads, PayloadReader.Read(batches));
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

    public enum AdversarialMode
    {
        OutOfBounds,
        DuplicateOutbox,
        NegativeAndZeroBudgets,
        ZeroMaxFrames,
        RefuseProgress,
    }

    private sealed class AdversarialStrategy(AdversarialMode mode) : IOrderedStrategy
    {
        private readonly List<int> active = [];

        public int TargetBytes => 0;

        public int GetFlushThreshold(int pendingBytes) => 0;

        public void Begin(IReadOnlyList<int> ready, IOrderedQueues queues)
        {
            active.Clear();
            active.AddRange(ready);
        }

        public bool Plan(IOrderedQueues queues, List<OutboxGrant> grants)
        {
            grants.Clear();
            switch (mode)
            {
                case AdversarialMode.OutOfBounds:
                    grants.Add(OutboxGrant.Budget(-1, 1024, 1024, 128));
                    grants.Add(OutboxGrant.Budget(999, 1024, 1024, 128));
                    if (active.Count > 0)
                        grants.Add(OutboxGrant.Budget(active[0], 1024, 1024, 128));
                    return true;
                case AdversarialMode.DuplicateOutbox:
                    if (active.Count > 0)
                    {
                        grants.Add(OutboxGrant.SingleFrame(active[0], 64));
                        grants.Add(OutboxGrant.SingleFrame(active[0], 64));
                    }
                    return true;
                case AdversarialMode.NegativeAndZeroBudgets:
                    foreach (var index in active)
                        grants.Add(new OutboxGrant(index, -50, 0, -10, null));
                    return true;
                case AdversarialMode.ZeroMaxFrames:
                    foreach (var index in active)
                        grants.Add(new OutboxGrant(index, 128, 128, 64, 0));
                    return true;
                case AdversarialMode.RefuseProgress:
                    return false;
                default:
                    return false;
            }
        }

        public void Exclude(int outbox) => active.Remove(outbox);

        public void Commit(IOrderedQueues queues) => active.RemoveAll(i => !queues.HasRuns(i));

        public void Reset() => active.Clear();
    }

    [Fact]
    public void should_support_an_alternative_fifo_single_frame_ordered_strategy()
    {
        var egress = new Egress(new FifoSingleFrameStrategy(fragmentSize: 64));
        var routeA = new SliceRoute(Role.Client, 1, 0);
        var routeB = new SliceRoute(Role.Client, 2, 0);
        var payloads = new[]
        {
            Enumerable.Repeat((byte)1, 20).ToArray(),
            Enumerable.Repeat((byte)2, 20).ToArray(),
            Enumerable.Repeat((byte)3, 150).ToArray(),
            Enumerable.Repeat((byte)4, 12).ToArray(),
        };

        egress.Begin(routeA, 0, long.MaxValue).WriteEncodedMessage(0, null, payloads[0]);
        Assert.True(egress.CommitFrame());
        egress.Begin(routeA, 0, long.MaxValue).WriteEncodedMessage(0, null, payloads[1]);
        Assert.True(egress.CommitFrame());
        egress.Begin(routeB, 0, long.MaxValue).WriteEncodedMessage(0, null, payloads[2]);
        Assert.True(egress.CommitFrame());
        egress.Begin(routeB, 0, long.MaxValue).WriteEncodedMessage(0, null, payloads[3]);
        Assert.True(egress.CommitFrame());

        var batches = new List<byte[]>();
        for (var guard = 0; !egress.IsEmpty && guard < 32; guard++)
            egress.Flush(batches.Add);

        Assert.True(egress.IsEmpty);
        Assert.Equal(0, egress.PendingBytes);
        // 2 small frames on routeA (1 per batch) + 3 fragments for 150B frame + 1 small frame on routeB = 6 batches.
        Assert.Equal(6, batches.Count);
        Assert.Equal(payloads, PayloadReader.Read(batches));
    }

    [Theory]
    [InlineData(AdversarialMode.OutOfBounds)]
    [InlineData(AdversarialMode.DuplicateOutbox)]
    [InlineData(AdversarialMode.NegativeAndZeroBudgets)]
    [InlineData(AdversarialMode.ZeroMaxFrames)]
    [InlineData(AdversarialMode.RefuseProgress)]
    public void should_preserve_all_frames_and_order_against_adversarial_ordered_strategies(
        AdversarialMode mode
    )
    {
        var egress = new Egress(new AdversarialStrategy(mode));
        var route = new SliceRoute(Role.Client, 1, 0);
        var payloads = new[]
        {
            Enumerable.Repeat((byte)10, 16).ToArray(),
            Enumerable.Repeat((byte)20, 48).ToArray(),
            Enumerable.Repeat((byte)30, 24).ToArray(),
        };

        foreach (var payload in payloads)
        {
            egress.Begin(route, 0, long.MaxValue).WriteEncodedMessage(0, null, payload);
            Assert.True(egress.CommitFrame());
        }

        var batches = new List<byte[]>();
        for (var guard = 0; !egress.IsEmpty && guard < 512; guard++)
            egress.Flush(batches.Add);

        Assert.True(egress.IsEmpty);
        Assert.Equal(0, egress.PendingBytes);
        Assert.Equal(payloads, PayloadReader.Read(batches));
    }
}
