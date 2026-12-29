#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class VersionNegotiation
{
    private readonly ProtocolDefinition protocol;
    private readonly MigrationTable migrations;

    public VersionNegotiation(ProtocolDefinition protocol, MigrationTable? migrations = null)
    {
        this.protocol = protocol;
        this.migrations = migrations ?? new MigrationTable(protocol);
    }

    public ErrorCode? Check(HandshakeMessage open, out VersionInfo? info, out MigrationPath? path)
    {
        info = null;
        path = null;
        if (open.Core.Major != EndpointRegistration.CoreVersion.Major)
            return ErrorCode.VersionMismatch;

        ProtocolDefinition targetProtocol;
        if (open.Protocol.Major == protocol.Version.Major)
        {
            targetProtocol = protocol;
        }
        else
        {
            path = migrations.FindPath(open.Protocol.Major);
            if (path == null)
                return ErrorCode.VersionMismatch;
            targetProtocol = path.OldestProtocol;
        }

        var version = targetProtocol.Version;
        info = targetProtocol.GetVersion(open.Protocol.Minor);
        if (open.Protocol.Minor <= version.Minor && info?.Fingerprint != open.Fingerprint)
            return ErrorCode.VersionMismatch;
        if (info?.Unsupported == true)
            return ErrorCode.UnsupportedVersion;

        return null;
    }

    public ISessionMigration? CreateSessionMigration(HandshakeMessage open, MigrationPath? path)
    {
        if (path == null)
            return null;
        var negotiated = open.Protocol.SelectLowerMinor(path.OldestProtocol.Version);
        return path.Instantiate(new MigrationContext(negotiated, protocol.Version));
    }

    public RefusalDetails CreateRefusal(ErrorCode reason) =>
        new RefusalDetails(
            reason,
            EndpointRegistration.CoreVersion,
            protocol.Version,
            migrations.GetReachableMajors()
        );

    public HandshakeMessage Prepare(
        DecisionAttempt attempt,
        HandshakeMessage open,
        VersionInfo? info,
        ISessionMigration? sessionMigration,
        HandshakeOutcome outcome
    )
    {
        if (outcome.RefusalReason is ErrorCode reason)
            return attempt.PrepareRefusal(
                CreateRefusal(reason),
                outcome.Payload,
                outcome.EncodePayload,
                sessionMigration
            );
        var targetProtocol = sessionMigration?.OlderBinding.Definition ?? protocol;
        var negotiatedVersion = open.Protocol.SelectLowerMinor(targetProtocol.Version);
        return attempt.PrepareAck(
            EndpointRegistration.CoreVersion.SelectLowerMinor(open.Core),
            negotiatedVersion,
            targetProtocol.GetVersion(negotiatedVersion.Minor)?.Fingerprint ?? 0,
            info?.DeprecationNote,
            outcome.Payload,
            sessionMigration
        );
    }
}
