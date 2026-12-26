using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

public class SendTests : SendSetup
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_not_keep_a_refused_message_for_later(bool isPrompt)
    {
        pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
        pair.Transports.Block();
        var error = Assert.Throws<ChannelException>(() =>
        {
            if (isPrompt)
                observer.SendPrompt(new Event("refused"));
            else
                observer.Send(new Event("refused"));
        });
        Assert.Equal(ErrorCode.Overload, error.Code);
        pair.Transports.Unblock();
        pair.Transports.Advance(1_000);
        Assert.Empty(pair.Received);
        observer.Send(new Event("accepted"));
        pair.Transports.Run();
        Assert.Equal(["event:accepted"], pair.Received);
    }

    [Fact]
    public async Task should_preserve_the_order_of_messages_sent_before_the_ack()
    {
        observer.Send(new Event("first"));
        var echo = observer.EchoAsync(new Echo(2), TestContext.Current.CancellationToken);
        observer.SendPrompt(new Position(3, "third"));
        pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
        Assert.Equal(["event:first", "echo:2", "position:3:third"], pair.Received);
        Assert.Equal(2u, await echo);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_apply_the_declared_limit_before_and_after_the_ack(bool isConnected)
    {
        if (isConnected)
            pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
        var message = new Event(new string('x', (int)Event.MessageType.Limit));
        var error = Assert.Throws<ChannelException>(() => observer.Send(message));
        Assert.Equal(ErrorCode.Invalid, error.Code);
    }
}
