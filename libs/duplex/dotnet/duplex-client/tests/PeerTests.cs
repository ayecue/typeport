using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests;

public class PeerTests : PeerSetup
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_log_in_to_a_provider(bool hasCustomCodec)
    {
        IPayloadCodec? codec = hasCustomCodec ? new MarkerPayloadCodec() : null;
        var service = CreateService(codec);
        var member = CreateMember("t0k", codec);

        hub.RunReadyWork();

        Assert.Equal("hello, ada", member.Ack?.Greeting);
        Assert.NotNull(member.Connection);
        Assert.Equal(member.Connection, service.Connection);
    }

    [Fact]
    public void should_keep_the_denial_and_let_another_member_in()
    {
        var service = CreateService();
        var member = CreateMember("guess");
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Denial, member.CloseReason);
        Assert.Equal(Denial.WrongToken, member.Denial);
        Assert.Null(service.Connection);
        Assert.Null(service.CloseReason);

        var next = CreateMember("t0k");
        hub.RunReadyWork();
        Assert.NotNull(next.Connection);
    }

    [Fact]
    public void should_connect_to_a_provider_that_starts_later()
    {
        var member = CreateMember("t0k");
        hub.RunReadyWork();
        Assert.Null(member.Connection);

        CreateService();
        hub.RunReadyWork();

        Assert.NotNull(member.Connection);
    }

    [Fact]
    public void should_open_again_with_a_new_channel_after_closing()
    {
        var service = CreateService();
        CreateMember("t0k");
        hub.RunReadyWork();
        service.Close();
        hub.RunReadyWork();
        Assert.Null(service.Connection);

        CreateService();
        var member = CreateMember("t0k");
        hub.RunReadyWork();

        Assert.NotNull(member.Connection);
    }
}
