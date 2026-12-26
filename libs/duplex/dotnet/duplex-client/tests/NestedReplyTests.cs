using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests;

public class NestedReplyTests : ClientSetup
{
    [Fact]
    public void should_resume_the_original_request_after_a_throwing_capacity_probe()
    {
        var channel = CreateUser();
        var failure = new ApplicationException();
        driver.OnCapacity = () => throw failure;
        Assert.Same(failure, Record.Exception(() => hub.RunReadyWork()));
        Assert.Empty(driver.SentBatches);
        now += RetryMilliseconds;
        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());
        Assert.Equal(1, driver.IdentityCount);
        Assert.Null(channel.CloseReason);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_ignore_the_outer_reply_after_a_nested_ack_installs_a_session(bool denial)
    {
        var codec = new MarkerPayloadCodec();
        var channel = CreateMember(codec);
        hub.RunReadyWork();
        driver.ReadFrames();
        codec.OnDecode = () =>
        {
            codec.OnDecode = null;
            var nested = CreateAck(
                Login.Definition,
                [MarkerPayloadCodec.Marker, .. EncodeSession("nested")]
            );
            nested.Connection = 9;
            Receive(Login.Definition, nested);
        };
        var outer = denial
            ? new Control(FrameKind.Refuse)
            {
                Reason = ErrorCode.Denial,
                Payload = [MarkerPayloadCodec.Marker, 1],
            }
            : CreateAck(Login.Definition, [MarkerPayloadCodec.Marker, .. EncodeSession("outer")]);
        Receive(Login.Definition, outer);
        hub.RunReadyWork();

        Assert.Equal(9u, channel.Connection);
        Assert.Equal("nested", channel.Ack?.Greeting);
        Assert.Null(channel.Denial);
        Assert.Equal(["ack:9"], events);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_only_close_the_connection_of_the_matching_input()
    {
        var codec = new MarkerPayloadCodec();
        CreateMember(codec);
        hub.RunReadyWork();
        driver.ReadFrames();
        codec.OnDecode = () =>
        {
            var unrelated = CreateAck(Login.Definition);
            unrelated.Id = 3;
            unrelated.Connection = 4;
            Receive(Login.Definition, unrelated);
            throw new ArgumentException();
        };
        var ack = CreateAck(
            Login.Definition,
            [MarkerPayloadCodec.Marker, .. EncodeSession("invalid")]
        );
        ack.Connection = 17;
        Receive(Login.Definition, ack);
        hub.RunReadyWork();

        var close = TestFrames.Decode(Assert.Single(driver.SentBatches));
        Assert.Equal(17u, close.Connection);
        Assert.Equal(["Close(MalformedMessage)"], close.Frames);
    }

    [Fact]
    public void should_ignore_a_matching_id_on_the_wrong_route_before_decoding()
    {
        var codec = new MarkerPayloadCodec { OnDecode = () => Assert.Fail("unrelated payload") };
        var channel = CreateMember(codec);
        hub.RunReadyWork();
        driver.ReadFrames();
        Receive(
            Login.Definition,
            CreateAck(Login.Definition, [MarkerPayloadCodec.Marker, .. EncodeSession("ignored")]),
            connection: 2
        );
        hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        Assert.Empty(driver.SentBatches);
    }
}
