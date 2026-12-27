#nullable enable
using System;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Client.Strategy;

/// <summary>The keyed output of one connection, limited to the messages that the client sends.</summary>
public sealed class ClientSession
{
    private readonly ClientCatalog catalog;
    private readonly IDeliverySender<Message, MessageType> sender;

    public ClientSession(ClientCatalog catalog, IDeliverySender<Message, MessageType> sender)
    {
        this.catalog = catalog ?? throw new ArgumentNullException(nameof(catalog));
        this.sender = sender ?? throw new ArgumentNullException(nameof(sender));
    }

    public uint Connection => sender.Connection;

    public SendSession Version => sender.Session;

    public long MaxMessage => sender.MaxMessage;

    public bool IsCurrent => sender.IsCurrent;

    public void Bind<TStrategy, TOptions>(MessageType type, TOptions options)
        where TStrategy : class, IDeliveryStrategy<TOptions>
    {
        catalog.ValidateNotification(type);
        sender.Bind<TStrategy, TOptions>(type, options);
    }

    public DeliveryStatus Submit<T>(T message)
        where T : Message, ISnapshotMessage
    {
        catalog.ValidateNotification(message.GetMessageType());
        return sender.Submit(message);
    }

    public bool Invalidate(MessageType type, uint key)
    {
        catalog.ValidateNotification(type);
        return sender.Invalidate(type, key);
    }

    /// <summary>Makes the pending values of every binding of this connection ready to send.</summary>
    public void Flush() => sender.Flush();
}
