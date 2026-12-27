using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

internal static class RequestSetup
{
    internal static CancellationToken Token => TestContext.Current.CancellationToken;

    internal static (
        Peers Peers,
        IDownload<Phase, uint, ulong> Download,
        IResponseWriter<Provider.Phase, uint> Writer,
        Inbound Request
    ) StartCount(Hub hub)
    {
        IResponseWriter<Provider.Phase, uint>? writer = null;
        var handlers = new Handlers
        {
            OnCount = async output =>
            {
                await output.StartAsync(Provider.Phase.Active);
                await output.WriteAsync(1);
                writer = output;
                return await new TaskCompletionSource<ulong>().Task;
            },
        };
        var peers = new Peers(
            hub,
            handlers,
            new ChannelOptions { StreamWindow = 1, WithoutHealthCheck = true }
        );
        peers.Connect();
        var count = peers.UserChannel.Count(new Count(2), Token);
        peers.PumpUntil(() => writer != null);
        var request = Assert.IsAssignableFrom<Inbound>(
            Assert.IsAssignableFrom<WriteWork>(writer).Entry
        );
        return (peers, count, writer!, request);
    }

    internal static void SendCancel(Peers peers) =>
        peers.Receiver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, frames) => frames.WriteCancel(0)
            )
        );

    internal static async Task AssertOverload(Task operation) =>
        Assert.Equal(
            ErrorCode.Overload,
            (await Assert.ThrowsAsync<ChannelException>(() => operation)).Code
        );
}
