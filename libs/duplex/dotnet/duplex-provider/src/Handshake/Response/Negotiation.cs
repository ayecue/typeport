#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class VersionNegotiation
{
    private readonly ProtocolDefinition protocol;

    public VersionNegotiation(ProtocolDefinition protocol) => this.protocol = protocol;

    public ErrorCode? Check(HandshakeMessage open, out VersionInfo? info)
    {
        info = null;
        var version = protocol.Version;
        if (
            open.Protocol.Major != version.Major
            || open.Core.Major != EndpointRegistration.CoreVersion.Major
        )
            return ErrorCode.VersionMismatch;
        info = protocol.GetVersion(open.Protocol.Minor);
        if (open.Protocol.Minor <= version.Minor && info?.Fingerprint != open.Fingerprint)
            return ErrorCode.VersionMismatch;
        if (info?.Unsupported == true)
            return ErrorCode.UnsupportedVersion;
        return null;
    }

    public RefusalDetails CreateRefusal(ErrorCode reason) =>
        new RefusalDetails(
            reason,
            EndpointRegistration.CoreVersion,
            protocol.Version,
            protocol.Version.Major
        );

    public HandshakeMessage Prepare(
        DecisionAttempt attempt,
        HandshakeMessage open,
        VersionInfo? info,
        HandshakeOutcome outcome
    )
    {
        if (outcome.RefusalReason is ErrorCode reason)
            return attempt.PrepareRefusal(
                CreateRefusal(reason),
                outcome.Payload,
                outcome.EncodePayload
            );
        var negotiatedVersion = open.Protocol.SelectLowerMinor(protocol.Version);
        return attempt.PrepareAck(
            EndpointRegistration.CoreVersion.SelectLowerMinor(open.Core),
            negotiatedVersion,
            protocol.GetVersion(negotiatedVersion.Minor)?.Fingerprint ?? 0,
            info?.DeprecationNote,
            outcome.Payload
        );
    }
}
