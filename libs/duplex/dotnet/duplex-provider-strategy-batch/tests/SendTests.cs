using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Batch.Tests;

public class SendTests : SendSetup
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_not_keep_a_refused_message_for_later(bool isPrompt)
    {
        pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        pair.Transports.Block();
        var error = Assert.Throws<ChannelException>(() =>
        {
            if (isPrompt)
                tracker.SendPrompt(new Notice("refused"));
            else
                tracker.Send(new Notice("refused"));
        });
        Assert.Equal(ErrorCode.Overload, error.Code);
        pair.Transports.Unblock();
        pair.Transports.Advance(1_000);
        Assert.Empty(pair.Received);
        tracker.Send(new Notice("accepted"));
        pair.Transports.Run();
        Assert.Equal(["notice:accepted"], pair.Received);
    }

    [Fact]
    public void should_send_messages_queued_before_the_first_client_in_order()
    {
        tracker.Send(new Notice("first"));
        tracker.SendPrompt(new Status("second", 2));
        pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        Assert.Equal(["notice:first", "status:2:second"], pair.Received);
    }

    [Fact]
    public void should_not_send_output_of_an_ended_connection_to_the_next_client()
    {
        var remote = pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        pair.Transports.Block();
        Assert.Throws<ChannelException>(() => tracker.Send(new Notice("refused")));
        remote.Close();
        pair.Transports.Unblock();
        pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        tracker.Send(new Notice("next"));
        pair.Transports.Run();
        Assert.Equal(["notice:next"], pair.Received);
    }
}
