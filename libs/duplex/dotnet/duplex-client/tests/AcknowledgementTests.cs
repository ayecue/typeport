using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests;

public class AcknowledgementTests : ClientSetup
{
    [Fact]
    public void should_keep_what_the_provider_acknowledges_with()
    {
        var channel = CreateMember();
        Session? greeting = null;
        channel.OnAck += _ => greeting = channel.Ack;
        hub.RunReadyWork();
        Assert.Null(channel.Ack);

        Receive(Login.Definition, CreateAck(Login.Definition, EncodeSession("hello")));

        Assert.Equal("hello", greeting?.Greeting);
        Assert.Equal(1u, channel.Connection);
        Assert.Null(channel.Denial);
    }

    [Fact]
    public void should_speak_an_older_minor_and_report_its_deprecation()
    {
        var channel = CreateUser();
        ActiveConnection? connection = null;
        channel.OnAck += value => connection = value;
        hub.RunReadyWork();
        var ack = CreateAck(Calculation.Definition, minor: 0);
        ack.Deprecation = "update";

        Receive(Calculation.Definition, ack);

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
        var channel = CreateUser();
        hub.RunReadyWork();
        driver.ReadFrames();
        var ack = CreateAck(Calculation.Definition);
        ack.Core = new VersionNumber((ushort)coreMajor, (ushort)coreMinor);
        ack.Protocol = new VersionNumber((ushort)major, (ushort)minor);
        ack.Fingerprint += (uint)difference;
        ack.Connection = 9;

        Receive(Calculation.Definition, ack);
        hub.RunReadyWork();

        var batch = TestFrames.Decode(Assert.Single(driver.SentBatches));
        Assert.Equal(9u, batch.Connection);
        Assert.Equal(["Close(VersionMismatch)"], batch.Frames);
        Assert.Equal(["close:VersionMismatch"], events);
        Assert.Null(channel.Connection);
        Assert.Null(channel.VersionRefusal);
    }

    [Theory]
    [InlineData("")]
    [InlineData("05")]
    [InlineData("016100")]
    public void should_close_a_connection_with_a_malformed_payload(string payload)
    {
        var channel = CreateMember();
        hub.RunReadyWork();
        driver.ReadFrames();

        Receive(Login.Definition, CreateAck(Login.Definition, TestFrames.DecodeHex(payload)));
        hub.RunReadyWork();

        Assert.Equal(["Close(MalformedMessage)"], driver.ReadFrames());
        Assert.Equal(["close:MalformedMessage"], events);
        Assert.Null(channel.Ack);
    }

    [Fact]
    public void should_keep_its_key_until_the_close_of_a_refused_ack_commits()
    {
        CreateMember();
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.QueuedBytes = FullQueue;
        Receive(Login.Definition, CreateAck(Login.Definition));
        hub.RunReadyWork();
        Assert.Empty(events);
        Assert.Throws<InvalidOperationException>(() => CreateMember());

        driver.QueuedBytes = 0;
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(["close:MalformedMessage"], events);
        Assert.Equal(["Close(MalformedMessage)"], driver.ReadFrames());
        CreateMember();
        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());
    }

    [Fact]
    public void should_reuse_the_alias_of_a_delayed_close()
    {
        for (var connection = 1u; connection <= 2; connection++)
        {
            CreateMember();
            hub.RunReadyWork();
            driver.QueuedBytes = FullQueue;
            var ack = CreateAck(Login.Definition);
            ack.Connection = connection;
            Receive(Login.Definition, ack);
            hub.RunReadyWork();
            driver.QueuedBytes = 0;
            // Another channel sends a batch before the close can.
            var user = CreateUser();
            hub.RunReadyWork();
            user.Close();
            driver.SentBatches.Clear();
            now += RetryMilliseconds;
            hub.RunReadyWork();

            var close = BatchReader.CreateFromBytes(Assert.Single(driver.SentBatches))!;
            Assert.Equal(1u, close.ReadNext()!.Value.Key.Alias);
        }
    }

    [Fact]
    public void should_keep_opening_after_an_ack_it_cant_read()
    {
        var channel = CreateUser();
        hub.RunReadyWork();
        var ack = CreateAck(Calculation.Definition);
        ack.Connection = 0;
        var batch = Encode(Calculation.Definition, CreateAck(Calculation.Definition));

        Receive(Calculation.Definition, ack);
        for (var length = 0; length < batch.Length; length++)
            transport.Receive(batch[..length]);
        hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);

        transport.Receive(batch);
        Assert.Equal(1u, channel.Connection);
    }

    [Fact]
    public void should_ignore_an_ack_if_its_codec_closes_the_channel()
    {
        var codec = new MarkerPayloadCodec();
        var channel = CreateMember(codec);
        codec.OnDecode = () => channel.Close();
        hub.RunReadyWork();
        driver.ReadFrames();

        Receive(
            Login.Definition,
            CreateAck(Login.Definition, [MarkerPayloadCodec.Marker, .. EncodeSession("hello")])
        );
        hub.RunReadyWork();

        Assert.Equal(["close:ClosedChannel"], events);
        Assert.Null(channel.Connection);
        Assert.Null(channel.Ack);
    }
}
