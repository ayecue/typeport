#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class MigrationPath
{
    private readonly IReadOnlyList<IMigrationFactory> entries;

    public MigrationPath(IReadOnlyList<IMigrationFactory> entries) => this.entries = entries;

    public ProtocolBinding OldestBinding => entries[0].Older;
    public ProtocolDefinition OldestProtocol => OldestBinding.Definition;

    public ISessionMigration Instantiate(MigrationContext context)
    {
        var steps = new Migration[entries.Count];
        for (var i = 0; i < entries.Count; i++)
            steps[i] = entries[i].Create(context);
        return new MigrationSession(OldestBinding, steps);
    }
}
