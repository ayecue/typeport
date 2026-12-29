#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class MigrationTable
{
    private readonly ProtocolDefinition protocol;
    private readonly Dictionary<ushort, IMigrationFactory> migrations = new();

    public MigrationTable(
        ProtocolDefinition protocol,
        IReadOnlyList<IMigrationFactory>? entries = null
    )
    {
        this.protocol = protocol;
        if (entries == null || entries.Count == 0)
            return;
        foreach (var entry in entries)
            Insert(entry);
        ValidateGraph();
    }

    public MigrationPath? FindPath(ushort major)
    {
        var native = protocol.Version.Major;
        var steps = new List<IMigrationFactory>();
        var visited = new HashSet<ushort>();
        var current = major;

        while (current < native)
        {
            if (!visited.Add(current) || !migrations.TryGetValue(current, out var step))
                return null;
            if (steps.Count > 0 && steps[steps.Count - 1].Newer.Definition != step.Older.Definition)
                return null;
            steps.Add(step);
            current = step.Newer.Definition.Version.Major;
        }

        if (
            steps.Count == 0
            || current != native
            || steps[steps.Count - 1].Newer.Definition != protocol
        )
            return null;

        return new MigrationPath(steps);
    }

    public ushort[] GetReachableMajors()
    {
        var native = protocol.Version.Major;
        var majors = new List<ushort>();
        foreach (var major in migrations.Keys.OrderBy(m => m))
        {
            if (FindPath(major) != null)
                majors.Add(major);
        }
        majors.Add(native);
        return majors.ToArray();
    }

    private void Insert(IMigrationFactory entry)
    {
        if (entry == null)
            throw new ArgumentNullException(nameof(entry));
        var older = entry.Older.Definition;
        var newer = entry.Newer.Definition;

        if (older.Channel != protocol.Channel || older.ChannelId != protocol.ChannelId)
            throw new ArgumentException(
                $"Migration source \"{older.Channel}\" does not match protocol \"{protocol.Channel}\"."
            );
        if (newer.Channel != protocol.Channel || newer.ChannelId != protocol.ChannelId)
            throw new ArgumentException(
                $"Migration target \"{newer.Channel}\" does not match protocol \"{protocol.Channel}\"."
            );
        if (older.Version.Major >= newer.Version.Major)
            throw new ArgumentException(
                $"Migration for \"{protocol.Channel}\" must target a newer major, got {older.Version.Major} to {newer.Version.Major}."
            );
        if (newer.Version.Major > protocol.Version.Major)
            throw new ArgumentException(
                $"Migration target major {newer.Version.Major} exceeds listener major {protocol.Version.Major}."
            );
        if (newer.Version.Major == protocol.Version.Major && newer != protocol)
            throw new ArgumentException(
                $"Final migration for \"{protocol.Channel}\" must target the listener's protocol definition."
            );

        var major = older.Version.Major;
        if (migrations.ContainsKey(major))
            throw new ArgumentException(
                $"Duplicate migration for \"{protocol.Channel}\" major {major}."
            );

        migrations[major] = entry;
    }

    private void ValidateGraph()
    {
        var native = protocol.Version.Major;

        foreach (var start in migrations.Values)
        {
            var visited = new HashSet<ushort>();
            var step = start;

            while (true)
            {
                var major = step.Older.Definition.Version.Major;
                if (!visited.Add(major))
                    throw new ArgumentException(
                        $"Cyclic migration for \"{protocol.Channel}\" at major {major}."
                    );

                var nextMajor = step.Newer.Definition.Version.Major;
                if (nextMajor == native)
                {
                    if (step.Newer.Definition != protocol)
                        throw new ArgumentException(
                            $"Final migration for \"{protocol.Channel}\" must target the listener's protocol definition."
                        );
                    break;
                }

                if (!migrations.TryGetValue(nextMajor, out var next))
                    throw new ArgumentException(
                        $"Missing migration for \"{protocol.Channel}\" major {nextMajor} to {native}."
                    );
                if (step.Newer.Definition != next.Older.Definition)
                    throw new ArgumentException(
                        $"Mismatched intermediate protocol definition for \"{protocol.Channel}\" major {nextMajor}."
                    );

                step = next;
            }
        }
    }
}
