using Typeport.Duplex.TestSupport.Tracking.Client;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.TestSupport;

/// <summary>Records what each tracking peer receives, in order.</summary>
internal sealed class TrackingPair
{
    public TransportPair Transports { get; } = new();

    public List<string> Received { get; } = [];

    public ObserverChannel CreateObserver(Transport transport, ChannelOptions? options = null) =>
        new(transport, new ObserverRecorder(Received), options ?? CreateOptions());

    public TrackerChannel CreateTracker(Transport transport, ChannelOptions? options = null) =>
        new(transport, new TrackerRecorder(Received), options ?? CreateOptions());

    public static ChannelOptions CreateOptions(bool skipValidation = false) =>
        new() { WithoutHealthCheck = true, SkipValidation = skipValidation };
}
