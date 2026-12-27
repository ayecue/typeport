#nullable enable
namespace Typeport.Duplex;

public sealed class HandshakeDecision<TAck, TDenial> : HandshakeValidationOutcome
{
    private HandshakeDecision(bool isAccepted, object? payload)
        : base(isAccepted, payload) { }

    public static HandshakeDecision<TAck, TDenial> Accept(TAck ack) => new(true, ack);

    public static HandshakeDecision<TAck, TDenial> Refuse(TDenial denial) => new(false, denial);
}
