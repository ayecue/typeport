using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests;

public class NestedReplyTests
{
    [Fact]
    public void should_resume_the_original_request_after_a_throwing_capacity_probe()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        var failure = new ApplicationException();
        fixture.driver.OnCapacity = () => throw failure;
        Assert.Same(failure, Record.Exception(() => fixture.hub.RunReadyWork()));
        Assert.Empty(fixture.driver.SentBatches);
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());
        Assert.Equal(1, fixture.driver.IdentityCount);
        Assert.Null(channel.CloseReason);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_ignore_the_outer_reply_after_a_nested_ack_installs_a_session(bool denial)
    {
        var fixture = new ClientSetup();
        var codec = new MarkerPayloadCodec();
        var channel = fixture.CreateMember(codec);
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        codec.OnDecode = () =>
        {
            codec.OnDecode = null;
            var nested = ClientSetup.CreateAck(
                Login.Definition,
                [MarkerPayloadCodec.Marker, .. ClientSetup.EncodeSession("nested")]
            );
            nested.Connection = 9;
            fixture.Receive(Login.Definition, nested);
        };
        var outer = denial
            ? new Control(FrameKind.Refuse)
            {
                Reason = ErrorCode.Denial,
                Payload = [MarkerPayloadCodec.Marker, 1],
            }
            : ClientSetup.CreateAck(
                Login.Definition,
                [MarkerPayloadCodec.Marker, .. ClientSetup.EncodeSession("outer")]
            );
        fixture.Receive(Login.Definition, outer);
        fixture.hub.RunReadyWork();

        Assert.Equal(9u, channel.Connection);
        Assert.Equal("nested", channel.Ack?.Greeting);
        Assert.Null(channel.Denial);
        Assert.Equal(["ack:9"], fixture.events);
        Assert.Empty(fixture.driver.SentBatches);
    }

    [Fact]
    public void should_only_close_the_connection_of_the_matching_input()
    {
        var fixture = new ClientSetup();
        var codec = new MarkerPayloadCodec();
        fixture.CreateMember(codec);
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        codec.OnDecode = () =>
        {
            var unrelated = ClientSetup.CreateAck(Login.Definition);
            unrelated.Id = 3;
            unrelated.Connection = 4;
            fixture.Receive(Login.Definition, unrelated);
            throw new ArgumentException();
        };
        var ack = ClientSetup.CreateAck(
            Login.Definition,
            [MarkerPayloadCodec.Marker, .. ClientSetup.EncodeSession("invalid")]
        );
        ack.Connection = 17;
        fixture.Receive(Login.Definition, ack);
        fixture.hub.RunReadyWork();

        var close = TestFrames.Decode(Assert.Single(fixture.driver.SentBatches));
        Assert.Equal(17u, close.Connection);
        Assert.Equal(["Close(MalformedMessage)"], close.Frames);
    }

    [Fact]
    public void should_ignore_a_matching_id_on_the_wrong_route_before_decoding()
    {
        var fixture = new ClientSetup();
        var codec = new MarkerPayloadCodec { OnDecode = () => Assert.Fail("unrelated payload") };
        var channel = fixture.CreateMember(codec);
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        fixture.Receive(
            Login.Definition,
            ClientSetup.CreateAck(
                Login.Definition,
                [MarkerPayloadCodec.Marker, .. ClientSetup.EncodeSession("ignored")]
            ),
            connection: 2
        );
        fixture.hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        Assert.Empty(fixture.driver.SentBatches);
    }
}
