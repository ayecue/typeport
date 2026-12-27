#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class DeliveryBinding
{
    private readonly ChannelLifecycle lifecycle;
    private readonly ISendPolicy<MessageType> policy;
    private readonly ChannelSettings settings;
    private readonly Hub hub;
    private readonly EndpointRoute route;

    public DeliveryBinding(
        ChannelLifecycle lifecycle,
        ISendPolicy<MessageType> policy,
        ChannelSettings settings,
        FrameOutput output,
        Transport transport
    )
    {
        this.lifecycle = lifecycle;
        this.policy = policy;
        this.settings = settings;
        hub = transport.Hub;
        route = output.Route;
    }

    public long MaxMessage => settings.MaxMessage;

    public DeliverySender CreateSender()
    {
        hub.VerifyOwner();
        var session = lifecycle.GetSession();
        if (session == null || !lifecycle.IsCurrent(session))
            throw ChannelException.CreateUnavailable();
        return new DeliverySender(this, session);
    }

    public bool IsCurrent(ActiveSession session) => lifecycle.IsCurrent(session);

    private SendDescription Describe(ActiveSession? session, MessageType type)
    {
        var description = policy.DescribeNotification(type, false);
        if (
            session == null
            || !lifecycle.IsCurrent(session)
            || !policy.SupportsSnapshot(type, session.CreateSendSession())
        )
            throw ChannelException.CreateUnavailable();
        return description;
    }

    public void Bind<TStrategy, TOptions>(
        ActiveSession? session,
        MessageType type,
        TOptions options
    )
        where TStrategy : class, IDeliveryStrategy<TOptions>
    {
        hub.VerifyOwner();
        using var callback = CallbackScope.Enter();
        Describe(session, type);
        route.Bind<TStrategy, TOptions>(
            session!.Connection,
            type,
            options,
            () => lifecycle.IsCurrent(session)
        );
    }

    public DeliveryStatus Submit(ActiveSession? session, Message message)
    {
        hub.VerifyOwner();
        using var callback = CallbackScope.Enter();
        try
        {
            return Store(session, message);
        }
        catch (ChannelException error)
        {
            lifecycle.Monitor?.CountOverload(error);
            throw;
        }
    }

    private DeliveryStatus Store(ActiveSession? session, Message message)
    {
        if (!(message is ISnapshotMessage snapshot))
            throw new ArgumentException("Expected a snapshot message.", nameof(message));
        var generation = lifecycle.Generation;
        var type = message.GetMessageType();
        if (generation != lifecycle.Generation)
            throw ChannelException.CreateUnavailable();
        var description = Describe(session, type);
        var binding = route.GetDeliveryTarget(session!.Connection, type);
        var frame = DeliveryEncoding.Encode(
            type,
            message,
            description,
            settings,
            session.Protocol.Minor,
            (int)Math.Min(binding.Limit, settings.MaxMessage)
        );
        if (!lifecycle.IsCurrent(session))
            throw ChannelException.CreateUnavailable();
        var key = snapshot.GetSnapshotKey();
        if (!lifecycle.IsCurrent(session))
            throw ChannelException.CreateUnavailable();
        return binding.Submit(key, frame);
    }

    public bool Invalidate(ActiveSession? session, MessageType type, uint key)
    {
        hub.VerifyOwner();
        using var callback = CallbackScope.Enter();
        return session != null
            && lifecycle.IsCurrent(session)
            && route.Invalidate(session.Connection, type, key);
    }

    public void Flush(ActiveSession? session)
    {
        hub.VerifyOwner();
        using var callback = CallbackScope.Enter();
        if (session != null && lifecycle.IsCurrent(session))
            route.FlushDelivery(session.Connection);
    }
}
