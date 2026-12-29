#nullable enable
using System;

namespace Typeport.Duplex.Internal.Provider;

/// <summary>What a provider replies to an <c>Open</c>, before payload encoding.</summary>
internal sealed class HandshakeOutcome
{
    public static readonly HandshakeOutcome Acceptance = new HandshakeOutcome(null, null, false);

    public HandshakeOutcome(ErrorCode? refusalReason, object? payload, bool encodePayload)
    {
        RefusalReason = refusalReason;
        Payload = payload;
        EncodePayload = encodePayload;
    }

    public ErrorCode? RefusalReason { get; }

    public bool EncodePayload { get; }

    public object? Payload { get; }

    public static HandshakeOutcome CreateFailure(ErrorCode reason) =>
        new HandshakeOutcome(reason, null, false);

    public static HandshakeOutcome ConvertError(Exception error) =>
        CreateFailure(
            error switch
            {
                UnhandledRequestException => ErrorCode.UnhandledMessage,
                ChannelException channel => channel.Code,
                _ => ErrorCode.HandlerFailure,
            }
        );
}
