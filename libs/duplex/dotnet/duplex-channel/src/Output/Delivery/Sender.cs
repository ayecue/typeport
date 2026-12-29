#nullable enable
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

// A connection number can repeat, so the sender stores the session itself.
internal sealed class DeliverySender : IDeliverySender<Message, MessageType>
{
    private readonly DeliveryBinding delivery;
    private readonly ActiveSession session;

    public DeliverySender(DeliveryBinding delivery, ActiveSession session)
    {
        this.delivery = delivery;
        this.session = session;
    }

    public uint Connection => session.Connection;

    public SendSession Session => session.CreateSendSession();

    public long MaxMessage => delivery.MaxMessage;

    public bool IsCurrent => delivery.IsCurrent(session);

    public void Bind<TStrategy, TOptions>(MessageType type, TOptions options)
        where TStrategy : class, IDeliveryStrategy<TOptions> =>
        delivery.Bind<TStrategy, TOptions>(session, type, options);

    public DeliveryStatus Submit(Message message) => delivery.Submit(session, message);

    public bool Invalidate(MessageType type, uint key) => delivery.Invalidate(session, type, key);

    public void Flush() => delivery.Flush(session);
}
