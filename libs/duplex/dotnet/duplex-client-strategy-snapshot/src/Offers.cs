#nullable enable
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Client.Strategy.Snapshot;

public static class ClientSnapshots
{
    /// <summary>
    /// Binds <paramref name="type"/> to the <see cref="Snapshots"/> registered on the transport until the connection ends.
    /// </summary>
    public static ClientSnapshotBinding<T> Bind<T>(
        IClientSender sender,
        MessageType type,
        SnapshotOptions options
    )
        where T : Message, ISnapshotMessage
    {
        var session = sender.GetSession();
        session.Bind<Snapshots, SnapshotOptions>(type, options);
        return new ClientSnapshotBinding<T>(session, type);
    }
}
