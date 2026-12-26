using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Exchange;

internal static class RequestSetup
{
    internal static CancellationToken Token => TestContext.Current.CancellationToken;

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
