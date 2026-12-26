#nullable enable
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Provider.Strategy.Snapshot;

public static class ProviderSnapshots
{
    /// <summary>
    /// Binds <paramref name="type"/> to the <see cref="Snapshots"/> registered on the transport until the connection ends.
    /// </summary>
    public static ProviderSnapshotBinding<T> Bind<T>(
        IProviderSender sender,
        MessageType type,
        SnapshotOptions options
    )
        where T : Message, ISnapshotMessage
    {
        var session = sender.GetSession();
        session.Bind<Snapshots, SnapshotOptions>(type, options);
        return new ProviderSnapshotBinding<T>(session, type);
    }
}
