#nullable enable
namespace Typeport.Duplex.Internal.Channel;

internal readonly struct Rejection
{
    public Rejection(uint exchangeId, ErrorCode code, Violation? violation)
    {
        ExchangeId = exchangeId;
        Code = code;
        Violation = violation;
    }

    public uint ExchangeId { get; }

    public ErrorCode Code { get; }

    public Violation? Violation { get; }
}
