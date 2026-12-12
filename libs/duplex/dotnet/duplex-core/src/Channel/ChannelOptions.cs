#nullable enable
namespace Typeport.Duplex;

public sealed class ChannelOptions
{
    public const long DefaultMaxMessage = 64L * 1024 * 1024;

    public const int DefaultMaxQueue = 2048;

    public HealthCheck? HealthCheck { get; set; }

    public bool WithoutHealthCheck { get; set; }

    public int MaxQueue { get; set; } = DefaultMaxQueue;

    public long? MaxMessage { get; set; }

    public bool SkipValidation { get; set; }

    /// <summary>Both peers must use the same codec.</summary>
    public IPayloadCodec? Codec { get; set; }
}

internal sealed class ChannelSettings
{
    public ChannelSettings(ChannelOptions options, Flavour? flavour)
    {
        if (
            !options.WithoutHealthCheck
            && (flavour == null || !flavour.WithoutHealthCheck || options.HealthCheck != null)
        )
        {
            HealthCheck = options.HealthCheck ?? flavour?.HealthCheck ?? HealthCheck.Default;
        }
        MaxQueue = options.MaxQueue;
        MaxMessage = options.MaxMessage ?? flavour?.MaxMessage ?? ChannelOptions.DefaultMaxMessage;
        Validates = !options.SkipValidation;
        Codec = options.Codec ?? BinaryPayloadCodec.Instance;
    }

    public HealthCheck? HealthCheck { get; }

    public int MaxQueue { get; }

    public long MaxMessage { get; }

    public bool Validates { get; }

    public IPayloadCodec Codec { get; }
}
