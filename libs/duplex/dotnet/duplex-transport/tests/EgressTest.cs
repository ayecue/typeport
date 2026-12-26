using System.Text.Json.Nodes;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;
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
        var path = Path.Combine(Scenario.Duplex, "fixtures", "batches.json");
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
}
