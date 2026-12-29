#nullable enable
using System.Collections.Generic;
using System.Linq;
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

/// <summary>A decoded control or a prepared reply. The encoded payload stays within its registration.</summary>
public sealed class HandshakeMessage
{
    internal HandshakeMessage(
        EndpointPolicy owner,
        Control control,
        EndpointAttempt? attempt = null,
        ISessionMigration? migration = null
    )
    {
        Owner = owner;
        AttemptIdentity = attempt?.Identity;
        Control = control;
        Migration = migration;
        Majors =
            control.Majors.Count == 0
                ? System.Array.Empty<ushort>()
                : System.Array.AsReadOnly(control.Majors.ToArray());
    }

    internal object? AttemptIdentity { get; }
    internal EndpointPolicy Owner { get; }
    internal Control Control { get; }
    internal ISessionMigration? Migration { get; }
    internal object Identity { get; } = new object();
    public FrameKind Kind => Control.Kind;
    public uint Id => Control.Id;
    public uint Connection => Control.Connection;
    public VersionNumber Core => Control.Core;
    public VersionNumber Protocol => Control.Protocol;
    public uint Fingerprint => Control.Fingerprint;
    public ErrorCode Reason => Control.Reason;
    public IReadOnlyList<ushort> Majors { get; }
}
