using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.OpenBatch;
using static Typeport.Duplex.Tests.ProviderSetup;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public class ReentrantHandshakeTests : AcceptanceSetup
{
    [Fact]
    public void should_replay_the_published_reply_during_its_first_flush()
    {
        PrepareAckFlush();
        var open = FixtureSetup.CreateOpenBatch();
        driver.OnSend = () => transport.Receive(open);
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(2, driver.ReadFrames().Count(frame => frame == "Ack"));
        Assert.Equal(["ack"], events);
    }

    [Fact]
    public void should_stop_publishing_an_obsolete_activation_when_the_connection_number_repeats()
    {
        var observed = new List<ActiveConnection>();
        channel.OnAck += _ =>
        {
            if (events.Count != 1)
                return;
            transport.Receive(EncodeClose());
            transport.Receive(EncodeOpen(2));
        };
        channel.OnAck += observed.Add;
        transport.Receive(EncodeOpen(1));
        Assert.Equal(["ack", "end:Denial", "ack"], events);
        Assert.Equal(1u, Assert.Single(observed).Connection);
    }

    [Fact]
    public void should_report_the_flush_failure_before_the_activation_failure()
    {
        PrepareAckFlush();
        var submission = new ApplicationException("submission");
        var activation = new TimeoutException("activation");
        driver.OnSend = () => throw submission;
        channel.OnAck += _ => throw activation;
        var error = Assert.Throws<AggregateException>(() => transport.Receive(EncodeOpen(1)));
        Assert.Equal([submission, activation], error.InnerExceptions);
        Assert.Equal(["ack"], events);
        Assert.Equal(1u, channel.Connection);
        transport.Receive(EncodeOpen(1));
        hub.RunReadyWork();
        Assert.Equal(["ack"], events);
    }

    [Fact]
    public void should_suppress_an_outer_refusal_id_during_nested_probes()
    {
        driver.OnCapacity = () =>
        {
            driver.OnCapacity = () => transport.Receive(EncodeOpen(7));
            transport.Receive(EncodeOpen(8, incompatible: true));
        };
        transport.Receive(EncodeOpen(7, incompatible: true));
        hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Equal(0, driver.IdentityCount);
        Assert.Collection(
            driver.ReadFrames(),
            frame => Assert.StartsWith("Refuse(id 8, reason VersionMismatch,", frame),
            frame => Assert.StartsWith("Refuse(id 7, reason VersionMismatch,", frame)
        );
    }

    [Fact]
    public void should_drop_blocked_probes_and_resume_a_decision_without_health_ticks()
    {
        channel.Close();
        driver.QueuedBytes = 16 << 20;
        var provider = CreateChannel(transport, []);
        hub.RunReadyWork();
        transport.Receive(EncodeOpen(2, incompatible: true));
        now += 10;
        Assert.False(hub.RunReadyWork());
        transport.Receive(EncodeOpen(3));
        transport.Receive(EncodeOpen(4));
        transport.Receive(EncodeOpen(5, incompatible: true));
        Assert.Empty(driver.SentBatches);
        driver.QueuedBytes = 0;
        now += 10;
        hub.RunReadyWork();
        Assert.Equal(1u, provider.Connection);
        Assert.StartsWith(
            "Ack(id 3,",
            Assert.Single(TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames)
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_keep_the_first_open_across_the_delivery_and_retirement_barriers(
        bool terminal
    )
    {
        transport.Receive(EncodeOpen(1));
        hub.RunReadyWork();
        driver.ReadFrames();
        channel.OnEnd += _ =>
        {
            transport.Receive(EncodeOpen(4));
            if (terminal)
                channel.Close();
        };
        var output = new BinaryWriter();
        var batch = new BatchWriter(output, BatchWriter.CoreMajor, 2);
        WriteSlice(
            ref batch,
            1,
            frames =>
            {
                frames.WriteMessage(
                    Log.MessageType.Id,
                    null,
                    writer => LogCodec.Write(writer, new Log("before close"))
                );
                frames.WriteControl(new Control(FrameKind.Close) { Reason = ErrorCode.Denial });
            }
        );
        WriteSlice(
            ref batch,
            0,
            frames =>
            {
                frames.WriteControl(CreateOpen(2));
                frames.WriteControl(CreateOpen(3));
            }
        );
        transport.Receive(output.ToArray());
        hub.RunReadyWork();
        if (terminal)
        {
            Assert.Equal(["ack", "end:Denial", "close:ClosedChannel"], events);
            Assert.Null(channel.Connection);
            Assert.Empty(driver.SentBatches);
            return;
        }
        Assert.Equal(["ack", "end:Denial", "ack"], events);
        Assert.Equal(1u, channel.Connection);
        Assert.StartsWith(
            "Ack(id 2,",
            Assert.Single(TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames)
        );
    }
}
