using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public abstract class BindingSetup : TransportSetup
{
    private protected readonly CallbackCodec codec = new();
    private protected readonly TrackerChannel channel;
    private protected readonly SnapshotOptions options;
    private protected readonly Snapshots strategy;
    private protected readonly byte[] close;

    private protected BindingSetup()
    {
        channel = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true, Codec = codec }
        );
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        options = new SnapshotOptions(limits, 100);
        strategy = transport.RegisterStrategy(new Snapshots(limits));
        channel.BindDelivery<Snapshots, SnapshotOptions>(Status.MessageType, options);
        close = TestFrames.Encode(
            Tracking.Definition.ChannelId,
            Role.Client,
            1,
            (_, frames) =>
                frames.WriteControl(new Control(FrameKind.Close) { Reason = ErrorCode.Denial })
        );
    }
}
