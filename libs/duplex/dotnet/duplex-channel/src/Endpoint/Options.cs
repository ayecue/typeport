#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex;

public sealed class ChannelOptions
{
    public const long DefaultMaxMessage = 64L * 1024 * 1024;

    public const int DefaultMaxQueue = 2048;

    public const int DefaultMaxPending = 16384;

    public const int DefaultMaxIncoming = 16384;

    public const int DefaultMaxActive = 8192;

    public HealthCheck? HealthCheck { get; set; }

    public bool WithoutHealthCheck { get; set; }

    public int MaxQueue { get; set; } = DefaultMaxQueue;

    public int MaxPending { get; set; } = DefaultMaxPending;

    public int MaxIncoming { get; set; } = DefaultMaxIncoming;

    public int MaxActive { get; set; } = DefaultMaxActive;

    public uint? StreamWindow { get; set; }

    public long? MaxMessage { get; set; }

    public bool SkipValidation { get; set; }

    /// <summary>Both peers must use the same codec.</summary>
    public IPayloadCodec? Codec { get; set; }

    /// <summary>
    /// Null records no metrics. <c>Typeport.Duplex.Metrics.Channel</c> supplies a collector, which channels can share.
    /// </summary>
    public IChannelObserverFactory? Observer { get; set; }
}
