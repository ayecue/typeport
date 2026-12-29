#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex;

public sealed class ProviderOptions
{
    public ProviderOptions(
        ChannelOptions? channel = null,
        IReadOnlyList<IMigrationFactory>? migrations = null
    )
    {
        Channel = channel ?? new ChannelOptions();
        Migrations = migrations ?? Array.Empty<IMigrationFactory>();
    }

    public ChannelOptions Channel { get; }
    public IReadOnlyList<IMigrationFactory> Migrations { get; }

    public static implicit operator ProviderOptions?(ChannelOptions? channel) =>
        channel == null ? null : new ProviderOptions(channel);
}
