#nullable enable
namespace Typeport.Duplex;

public sealed class HandshakeType
{
    public HandshakeType(PayloadType? open, PayloadType? ack, PayloadType? refusal)
    {
        Open = open;
        Ack = ack;
        Refusal = refusal;
    }

    public PayloadType? Open { get; }

    public PayloadType? Ack { get; }

    public PayloadType? Refusal { get; }
}
