#nullable enable
namespace Typeport.Duplex.OpenTelemetry;

internal static class AttributeFormatter
{
    public static string? GetReason(ErrorCode? code) =>
        code switch
        {
            ErrorCode.ClosedChannel => "closed_channel",
            ErrorCode.Timeout => "timeout",
            ErrorCode.VersionMismatch => "version_mismatch",
            ErrorCode.Busy => "busy",
            ErrorCode.ConnectionLoss => "connection_loss",
            ErrorCode.Panic => "panic",
            ErrorCode.UnhandledMessage => "unhandled_message",
            ErrorCode.DroppedMessage => "dropped_message",
            ErrorCode.HandlerFailure => "handler_failure",
            ErrorCode.MalformedMessage => "malformed_message",
            ErrorCode.UnsupportedVersion => "unsupported_version",
            ErrorCode.Denial => "denial",
            ErrorCode.Cancellation => "cancellation",
            ErrorCode.Insecure => "insecure",
            ErrorCode.Overload => "overload",
            ErrorCode.Invalid => "invalid",
            _ => null,
        };

    public static string? GetFailureCategory(FailureCategory? failure) =>
        failure switch
        {
            FailureCategory.Read => "read",
            FailureCategory.Write => "write",
            FailureCategory.Flush => "flush",
            FailureCategory.Framing => "framing",
            FailureCategory.Security => "security",
            _ => null,
        };

    public static string? GetHandshakeState(HandshakeState? state) =>
        state switch
        {
            HandshakeState.Idle => "idle",
            HandshakeState.InFlight => "in_flight",
            HandshakeState.Validating => "validating",
            HandshakeState.Processing => "processing",
            HandshakeState.Success => "success",
            _ => null,
        };
}
