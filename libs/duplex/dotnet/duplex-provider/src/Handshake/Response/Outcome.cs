#nullable enable
using System;

namespace Typeport.Duplex.Internal.Provider;

/// <summary>What a provider replies to an <c>Open</c>, before payload encoding.</summary>
internal sealed class OpenOutcome
{
    public static readonly OpenOutcome Acceptance = new OpenOutcome(null, null, false);

    public OpenOutcome(ErrorCode? refusalReason, object? payload, bool encodePayload)
    {
        RefusalReason = refusalReason;
        Payload = payload;
        EncodePayload = encodePayload;
    }

    public ErrorCode? RefusalReason { get; }

    public bool EncodePayload { get; }

    public object? Payload { get; }

    public static OpenOutcome CreateFailure(ErrorCode reason) =>
        new OpenOutcome(reason, null, false);

    public static OpenOutcome ConvertError(Exception error) =>
        CreateFailure(
            error switch
            {
                UnhandledRequestException => ErrorCode.UnhandledMessage,
                ChannelException channel => channel.Code,
                _ => ErrorCode.HandlerFailure,
            }
        );
}
