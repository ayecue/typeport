#nullable enable
namespace Typeport.Duplex;

public sealed class Flavour
{
    public Flavour(
        string transport,
        HealthCheck? healthCheck,
        uint? maxMessage,
        bool withoutHealthCheck = false,
        uint? timeout = null,
        uint? streamWindow = null
    )
    {
        Transport = transport;
        HealthCheck = healthCheck;
        MaxMessage = maxMessage;
        WithoutHealthCheck = withoutHealthCheck;
        Timeout = timeout;
        StreamWindow = streamWindow;
    }

    public string Transport { get; }

    public HealthCheck? HealthCheck { get; }

    public uint? MaxMessage { get; }

    public bool WithoutHealthCheck { get; }

    public uint? Timeout { get; }

    public uint? StreamWindow { get; }
}
