#nullable enable
using System.Collections.Generic;
using System.Linq;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex;

public sealed class VersionRefusal
{
    private VersionRefusal(
        VersionNumber provider,
        VersionNumber client,
        IReadOnlyList<ushort> providerMajors,
        VersionSubject subject,
        VersionConflict conflict
    )
    {
        Provider = provider;
        Client = client;
        ProviderMajors = providerMajors;
        Subject = subject;
        Conflict = conflict;
    }

    public VersionNumber Provider { get; }

    public VersionNumber Client { get; }

    /// <summary>Its own major and the majors it migrates.</summary>
    public IReadOnlyList<ushort> ProviderMajors { get; }

    public VersionSubject Subject { get; }

    public VersionConflict Conflict { get; }

    public bool IsProviderUpdate => Conflict == VersionConflict.OlderProvider;

    internal static VersionRefusal? Create(HandshakeMessage refusal, VersionNumber client)
    {
        if (
            refusal.Reason != ErrorCode.VersionMismatch
            && refusal.Reason != ErrorCode.UnsupportedVersion
        )
            return null;
        var majors = refusal.Majors;
        if (refusal.Core.Major != EndpointRegistration.CoreVersion.Major)
        {
            var core = EndpointRegistration.CoreVersion;
            var difference = FindConflict(refusal.Reason, refusal.Core, core, false);
            return new VersionRefusal(refusal.Core, core, majors, VersionSubject.Core, difference);
        }
        var provider = refusal.Protocol;
        var isAccepted = provider.Major == client.Major || majors.Contains(client.Major);
        var conflict = FindConflict(refusal.Reason, provider, client, isAccepted);
        return new VersionRefusal(provider, client, majors, VersionSubject.Protocol, conflict);
    }

    /// <summary>
    /// Without a <c>Refuse</c>, only the core major of the provider is known: the minor is 0 and
    /// <see cref="ProviderMajors"/> is empty.
    /// </summary>
    internal static VersionRefusal? CreateForCore(byte major)
    {
        var provider = new VersionNumber(major, 0);
        var core = EndpointRegistration.CoreVersion;
        if (major == 0 || provider.Major == core.Major)
            return null;
        var conflict = FindConflict(ErrorCode.VersionMismatch, provider, core, false);
        return new VersionRefusal(
            provider,
            core,
            System.Array.Empty<ushort>(),
            VersionSubject.Core,
            conflict
        );
    }

    private static VersionConflict FindConflict(
        ErrorCode reason,
        VersionNumber provider,
        VersionNumber client,
        bool acceptsClientMajor
    )
    {
        if (reason == ErrorCode.UnsupportedVersion)
            return VersionConflict.NewerProvider;
        if (acceptsClientMajor)
            return VersionConflict.DefinitionDifference;
        return provider.Major < client.Major
            ? VersionConflict.OlderProvider
            : VersionConflict.NewerProvider;
    }

    public override string ToString()
    {
        var provider = Subject == VersionSubject.Core ? "provider's duplex core" : "provider";
        if (Conflict == VersionConflict.DefinitionDifference)
            return Provider.Equals(Client)
                ? $"The {provider} and the client are both at version {Provider} but their definitions differ; rebuild one of them."
                : $"The {provider} at version {Provider} accepts the client's version {Client} but their definitions of it differ; rebuild one of them.";
        var requirement = Provider.Major == Client.Major ? Client.ToString() : $"{Client.Major}.x";
        var target = IsProviderUpdate ? "provider" : "client";
        return $"The {provider} is at version {Provider} which does not satisfy the client requirement of {requirement}. Please update the {target}.";
    }
}
