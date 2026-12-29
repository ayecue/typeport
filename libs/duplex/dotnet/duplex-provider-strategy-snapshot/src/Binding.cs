#nullable enable
using System;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Provider.Strategy.Snapshot;

/// <summary>The pending values of one message type on one connection.</summary>
public sealed class ProviderSnapshotBinding<T>
    where T : Message, ISnapshotMessage
{
    private readonly ProviderSession session;
    private readonly MessageType type;

    internal ProviderSnapshotBinding(ProviderSession session, MessageType type)
    {
        this.session = session;
        this.type = type;
    }

    /// <summary>Replaces the pending value of the same key. A failed submission retains it and isn't retried.</summary>
    public DeliveryStatus Submit(T message)
    {
        if (message.GetMessageType() != type)
            throw new ArgumentException($"Expected a value of {type}.", nameof(message));
        return session.Submit(message);
    }

    public bool Invalidate(uint key) => session.Invalidate(type, key);

    /// <summary>Makes the pending values of every binding of this connection ready to send.</summary>
    public void Flush() => session.Flush();
}
