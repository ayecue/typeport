#nullable enable
namespace Typeport.Duplex;

public abstract class OpeningDecision
{
    private protected OpeningDecision(bool isAccepted, object? payload)
    {
        IsAccepted = isAccepted;
        Payload = payload;
    }

    public bool IsAccepted { get; }

    public object? Payload { get; }
}
