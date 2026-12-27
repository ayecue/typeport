using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Pressure;

internal sealed class DrainSetup : IDisposable
{
    internal const long Full = 1 << 24;
    internal readonly Peers peers = new(new Hub(() => 0), new Handlers());
    internal readonly IUpload<long, Unit, long> sum;

    internal DrainSetup()
    {
        peers.Connect();
        Driver.Remote = null;
        sum = peers.UserChannel.Sum(new Sum(), TestContext.Current.CancellationToken);
        peers.Hub.RunReadyWork();
        Driver.Frames.Clear();
    }

    internal Peer Driver => peers.Caller;

    internal void RejectUnknown() =>
        Driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, encoder) => encoder.WriteEncodedMessage(100, 42, [])
            )
        );

    internal void Resume()
    {
        Driver.QueuedBytes = 0;
        Driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
    }

    public void Dispose() => sum.Dispose();
}
