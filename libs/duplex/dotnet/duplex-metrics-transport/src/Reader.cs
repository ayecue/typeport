#nullable enable
using Typeport.Duplex.Internal.Diagnostics.Network;

namespace Typeport.Duplex.Diagnostics.Network;

/// <summary>Does not retain the transport, and returns its last sample after the end.</summary>
public sealed class MetricsReader
{
    private readonly TransportRecorder recorder;

    internal MetricsReader(TransportRecorder recorder) => this.recorder = recorder;

    /// <summary>Requires the hub's owner until the transport has ended. Takes constant time.</summary>
    public TransportMetrics Read() => recorder.Read();
}
