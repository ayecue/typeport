using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public class ItemWriterTests
{
    [Fact]
    public async Task should_bind_each_response_segment_to_its_own_payload()
    {
        var codec = new RecordingCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var count = peers.UserChannel.Count(new Count(3), Token);
        for (var item = 1u; item <= 3; item++)
        {
            var read = count.ReadAsync().AsTask();
            peers.PumpUntil(() => read.IsCompleted);
            Assert.Equal(item, (await read).Value);
        }
        peers.PumpUntil(() => count.Result.IsCompleted);
        Assert.Equal(6ul, await count.Result);
        Assert.Equal<PayloadOperations>(
            [
                Provider.CountCodec.ResponseStartOperations,
                Provider.CountCodec.ResponseItemOperations,
                Provider.CountCodec.ResponseItemOperations,
                Provider.CountCodec.ResponseItemOperations,
                Provider.CountCodec.ResponseEndOperations,
            ],
            codec.Operations
        );
    }

    [Fact]
    public async Task should_convert_a_repeated_item_once_when_capacity_runs_out()
    {
        var codec = new RecordingCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        await sum.Writer.WriteAsync(1);
        peers.Hub.RunReadyWork();
        codec.OnEncode = () => peers.Caller.QueuedBytes = 1 << 24;
        var write = sum.Writer.WriteAsync(2).AsTask();
        peers.Hub.RunReadyWork();
        Assert.False(write.IsCompleted);
        codec.OnEncode = null;
        peers.Caller.QueuedBytes = 0;
        peers.Caller.Transport.ResumeWrites();
        peers.PumpUntil(() => write.IsCompleted);
        await write;
        Assert.Equal<PayloadOperations>(
            [SumCodec.MessageItemOperations, SumCodec.MessageItemOperations],
            codec.Operations
        );
        await sum.Writer.FinishAsync();
        peers.PumpUntil(() => sum.Result.IsCompleted);
        Assert.Equal(3, await sum.Result);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_validate_every_repeated_item(bool custom)
    {
        var codec = custom ? new RecordingCodec() : null;
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        for (var item = 0; item < 1000; item++)
        {
            var write = sum.Writer.WriteAsync(item).AsTask();
            peers.PumpUntil(() => write.IsCompleted);
            await write;
        }
        var excess = sum.Writer.WriteAsync(1000).AsTask();
        peers.PumpUntil(() => excess.IsCompleted);
        var error = await Assert.ThrowsAsync<ChannelException>(() => excess);
        Assert.Equal(Requirement.MaxLength, error.Violation?.Requirement);
        if (codec != null)
            Assert.Equal(1000, codec.Operations.Count);
    }
}
