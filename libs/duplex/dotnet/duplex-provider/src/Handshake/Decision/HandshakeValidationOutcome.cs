#nullable enable
namespace Typeport.Duplex;

public abstract class HandshakeValidationOutcome
{
    private protected HandshakeValidationOutcome(bool isAccepted, object? payload)
    {
        IsAccepted = isAccepted;
        Payload = payload;
    }

    public bool IsAccepted { get; }

    public object? Payload { get; }
}
