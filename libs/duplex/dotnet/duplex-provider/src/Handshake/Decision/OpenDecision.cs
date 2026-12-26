#nullable enable
namespace Typeport.Duplex;

public sealed class OpenDecision<TAck, TDenial> : OpeningDecision
{
    private OpenDecision(bool isAccepted, object? payload)
        : base(isAccepted, payload) { }

    public static OpenDecision<TAck, TDenial> Accept(TAck ack) => new(true, ack);

    public static OpenDecision<TAck, TDenial> Refuse(TDenial denial) => new(false, denial);
}
