#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ChannelSettings
{
    public ChannelSettings(
        ChannelOptions options,
        Flavour? flavour,
        Role role,
        uint defaultStreamWindow,
        ProtocolBinding binding
    )
    {
        if (
            !options.WithoutHealthCheck
            && (flavour == null || !flavour.WithoutHealthCheck || options.HealthCheck != null)
        )
        {
            HealthCheck = options.HealthCheck ?? flavour?.HealthCheck ?? HealthCheck.Default;
        }
        MaxQueue = options.MaxQueue;
        MaxIncoming = options.MaxIncoming;
        MaxActive = options.MaxActive;
        MaxPending = options.MaxPending;
        Timeout = flavour?.Timeout;
        StreamWindow = options.StreamWindow ?? flavour?.StreamWindow ?? defaultStreamWindow;
        ValidatesInput = role == Role.Provider;
        MaxMessage = options.MaxMessage ?? flavour?.MaxMessage ?? ChannelOptions.DefaultMaxMessage;
        Validates = !options.SkipValidation;
        Codec = new ChannelCodec(binding, options.Codec);
        Observer = options.Observer;
    }

    public HealthCheck? HealthCheck { get; }

    public int MaxQueue { get; }

    public int MaxIncoming { get; }

    public int MaxActive { get; }

    public int MaxPending { get; }

    public uint? Timeout { get; }

    public uint StreamWindow { get; }

    public bool ValidatesInput { get; }

    public long GetBodyLimit(MessageType type) =>
        Validates && !ValidatesInput ? type.Limit : long.MaxValue;

    public long MaxMessage { get; }

    public bool Validates { get; }

    public ChannelCodec Codec { get; }

    public IChannelObserverFactory? Observer { get; }
}
