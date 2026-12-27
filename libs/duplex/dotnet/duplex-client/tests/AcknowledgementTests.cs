using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests;

public class AcknowledgementTests
{
    [Fact]
    public void should_keep_what_the_provider_acknowledges_with()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateMember();
        Session? greeting = null;
        channel.OnAck += _ => greeting = channel.Ack;
        fixture.hub.RunReadyWork();
        Assert.Null(channel.Ack);

        fixture.Receive(
            Login.Definition,
            ClientSetup.CreateAck(Login.Definition, ClientSetup.EncodeSession("hello"))
        );

        Assert.Equal("hello", greeting?.Greeting);
        Assert.Equal(1u, channel.Connection);
        Assert.Null(channel.Denial);
    }

    [Fact]
    public void should_speak_an_older_minor_and_report_its_deprecation()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        ActiveConnection? connection = null;
        channel.OnAck += value => connection = value;
        fixture.hub.RunReadyWork();
        var ack = ClientSetup.CreateAck(Calculation.Definition, minor: 0);
        ack.Deprecation = "update";

        fixture.Receive(Calculation.Definition, ack);

        Assert.Equal(new VersionNumber(1, 0), channel.Version);
        Assert.Equal("update", connection?.DeprecationNote);
        Assert.Equal(Calculation.Definition.Version, connection?.DeprecatedVersion);
    }

    [Theory]
    [InlineData(2, 0, 1, 1, 0)]
    [InlineData(1, 9, 1, 1, 0)]
    [InlineData(1, 0, 2, 1, 0)]
    [InlineData(1, 0, 1, 2, 0)]
    [InlineData(1, 0, 1, 1, 1)]
    public void should_close_a_connection_with_versions_it_cant_speak(
        int coreMajor,
        int coreMinor,
        int major,
        int minor,
        int difference
    )
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        var ack = ClientSetup.CreateAck(Calculation.Definition);
        ack.Core = new VersionNumber((ushort)coreMajor, (ushort)coreMinor);
        ack.Protocol = new VersionNumber((ushort)major, (ushort)minor);
        ack.Fingerprint += (uint)difference;
        ack.Connection = 9;

        fixture.Receive(Calculation.Definition, ack);
        fixture.hub.RunReadyWork();

        var batch = TestFrames.Decode(Assert.Single(fixture.driver.SentBatches));
        Assert.Equal(9u, batch.Connection);
        Assert.Equal(["Close(VersionMismatch)"], batch.Frames);
        Assert.Equal(["close:VersionMismatch"], fixture.events);
        Assert.Null(channel.Connection);
        Assert.Null(channel.VersionRefusal);
    }

    [Theory]
    [InlineData("")]
    [InlineData("05")]
    [InlineData("016100")]
    public void should_close_a_connection_with_a_malformed_payload(string payload)
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateMember();
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();

        fixture.Receive(
            Login.Definition,
            ClientSetup.CreateAck(Login.Definition, TestFrames.DecodeHex(payload))
        );
        fixture.hub.RunReadyWork();

        Assert.Equal(["Close(MalformedMessage)"], fixture.driver.ReadFrames());
        Assert.Equal(["close:MalformedMessage"], fixture.events);
        Assert.Null(channel.Ack);
    }

    [Fact]
    public void should_keep_its_key_until_the_close_of_a_refused_ack_commits()
    {
        var fixture = new ClientSetup();
        fixture.CreateMember();
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        fixture.driver.QueuedBytes = ClientSetup.FullQueue;
        fixture.Receive(Login.Definition, ClientSetup.CreateAck(Login.Definition));
        fixture.hub.RunReadyWork();
        Assert.Empty(fixture.events);
        Assert.Throws<InvalidOperationException>(() => fixture.CreateMember());

        fixture.driver.QueuedBytes = 0;
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(["close:MalformedMessage"], fixture.events);
        Assert.Equal(["Close(MalformedMessage)"], fixture.driver.ReadFrames());
        fixture.CreateMember();
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());
    }

    [Fact]
    public void should_reuse_the_alias_of_a_delayed_close()
    {
        var fixture = new ClientSetup();
        for (var connection = 1u; connection <= 2; connection++)
        {
            fixture.CreateMember();
            fixture.hub.RunReadyWork();
            fixture.driver.QueuedBytes = ClientSetup.FullQueue;
            var ack = ClientSetup.CreateAck(Login.Definition);
            ack.Connection = connection;
            fixture.Receive(Login.Definition, ack);
            fixture.hub.RunReadyWork();
            fixture.driver.QueuedBytes = 0;
            // Another channel sends a batch before the close can.
            var user = fixture.CreateUser();
            fixture.hub.RunReadyWork();
            user.Close();
            fixture.driver.SentBatches.Clear();
            fixture.now += ClientSetup.RetryMilliseconds;
            fixture.hub.RunReadyWork();

            var close = BatchReader.CreateFromBytes(Assert.Single(fixture.driver.SentBatches))!;
            Assert.Equal(1u, close.ReadNext()!.Value.Key.Alias);
        }
    }

    [Fact]
    public void should_continue_the_handshake_after_an_ack_it_cant_read()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        fixture.hub.RunReadyWork();
        var ack = ClientSetup.CreateAck(Calculation.Definition);
        ack.Connection = 0;
        var batch = ClientSetup.Encode(
            Calculation.Definition,
            ClientSetup.CreateAck(Calculation.Definition)
        );

        fixture.Receive(Calculation.Definition, ack);
        for (var length = 0; length < batch.Length; length++)
            fixture.transport.Receive(batch[..length]);
        fixture.hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);

        fixture.transport.Receive(batch);
        Assert.Equal(1u, channel.Connection);
    }

    [Fact]
    public void should_ignore_an_ack_if_its_codec_closes_the_channel()
    {
        var fixture = new ClientSetup();
        var codec = new MarkerPayloadCodec();
        var channel = fixture.CreateMember(codec);
        codec.OnDecode = () => channel.Close();
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();

        fixture.Receive(
            Login.Definition,
            ClientSetup.CreateAck(
                Login.Definition,
                [MarkerPayloadCodec.Marker, .. ClientSetup.EncodeSession("hello")]
            )
        );
        fixture.hub.RunReadyWork();

        Assert.Equal(["close:ClosedChannel"], fixture.events);
        Assert.Null(channel.Connection);
        Assert.Null(channel.Ack);
    }
}
