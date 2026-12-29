using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Exchange;

public class CodecTests
{
    [Fact]
    public async Task should_recheck_capacity_and_keep_a_prepared_terminal_without_reencoding()
    {
        var codec = new CallbackCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        var encoded = 0;
        codec.OnEncode = () =>
        {
            peers.Receiver.QueuedBytes = 1 << 24;
            encoded++;
        };
        var call = peers.UserChannel.AddAsync(new Add(1, 2), TestContext.Current.CancellationToken);
        peers.Hub.RunReadyWork();
        Assert.False(call.IsCompleted);
        Assert.Empty(peers.Receiver.Frames);
        peers.Receiver.QueuedBytes = 0;
        peers.Receiver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.Equal(1, encoded);
        Assert.True(call.IsCompletedSuccessfully);
        Assert.Equal(3, await call);
    }

    [Fact]
    public async Task should_discard_an_item_cancelled_inside_its_codec()
    {
        var codec = new CallbackCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), TestContext.Current.CancellationToken);
        codec.OnEncode = sum.Dispose;
        var write = sum.Writer.WriteAsync(42).AsTask();
        peers.Caller.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.DoesNotContain(peers.Caller.Frames, frame => frame.StartsWith("MessageItem("));
        Assert.Contains("Cancel(id 0)", peers.Caller.Frames);
        Assert.True(sum.Result.IsCanceled);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => write);
    }
}
