using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests.Pressure;

internal static class RotationSetup
{
    internal const long Full = 1 << 24;
    internal static readonly ChannelOptions Options = new() { WithoutHealthCheck = true };

    internal static void ReceiveControl(Peers peers, Control control) =>
        peers.Receiver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, encoder) => encoder.WriteControl(control)
            )
        );

    internal static TrackerChannel ConnectTracker(Peer driver)
    {
        driver.Remote = null;
        var tracker = new TrackerChannel(driver.Transport, new TrackerRouter(), Options);
        driver.Transport.Hub.RunReadyWork();
        driver.Transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        driver.Transport.Hub.RunReadyWork();
        driver.Frames.Clear();
        return tracker;
    }

    internal static void RejectUnknown(Peer driver, TrackerChannel tracker, uint id) =>
        driver.Transport.Receive(
            TestFrames.Encode(
                Tracking.Definition.ChannelId,
                Role.Client,
                tracker.Connection!.Value,
                (_, encoder) => encoder.WriteEncodedMessage(100, id, [])
            )
        );
}
