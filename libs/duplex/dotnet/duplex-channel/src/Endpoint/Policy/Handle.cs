#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Integration;

/// <summary>Application operations for one registration. Control transitions require a separate live scope.</summary>
public sealed class EndpointHandle
{
    private readonly ChannelLifecycle lifecycle;
    private readonly ISendPolicy<MessageType> policy;
    private readonly Hub hub;
    private readonly NotificationSender sender;
    private readonly FrameOutput output;
    private readonly DeliveryBinding delivery;
    private readonly ChannelEventSource events;

    internal EndpointHandle(Hub hub, ChannelSetup setup, ISendPolicy<MessageType> policy)
    {
        this.hub = hub;
        lifecycle = setup.Lifecycle;
        this.policy = policy;
        sender = setup.Sender;
        output = setup.Output;
        delivery = setup.Delivery;
        events = setup.Events;
    }

    public uint? Connection => lifecycle.GetSession()?.Connection;

    public VersionNumber? Version => lifecycle.GetSession()?.Protocol;

    public ErrorCode? CloseReason => lifecycle.CloseReason;

    public Health Health => lifecycle.GetHealth();

    internal IChannelObserver? Observer => lifecycle.Monitor?.Observer;

    public event Action<ErrorCode>? OnEnd
    {
        add => events.OnEnd += value;
        remove => events.OnEnd -= value;
    }

    public event Action<ErrorCode>? OnClose
    {
        add => events.OnClose += value;
        remove => events.OnClose -= value;
    }

    public event Action<Health>? OnHealth
    {
        add => events.OnHealth += value;
        remove => events.OnHealth -= value;
    }

    public void Close(ErrorCode reason = ErrorCode.ClosedChannel)
    {
        VerifyOwner();
        using var callback = CallbackScope.Enter();
        lifecycle.Close(reason, true);
    }

    public void RunHealthCheck()
    {
        VerifyOwner();
        using var callback = CallbackScope.Enter();
        lifecycle.RunHealthCheck();
    }

    public void Send(Message message) => Send(message, false);

    public void SendPrompt(Message message) => Send(message, true);

    private void Send(Message message, bool prompt)
    {
        VerifyOwner();
        using var callback = CallbackScope.Enter();
        var generation = lifecycle.Generation;
        var session = lifecycle.GetSession();
        var type = message.GetMessageType();
        if (generation != lifecycle.Generation)
            throw ChannelException.CreateChannelEnd(
                session?.EndReason ?? lifecycle.CloseReason ?? ErrorCode.ClosedChannel
            );
        var description = policy.DescribeNotification(type, prompt);
        try
        {
            sender.Send(lifecycle, session, type, description, message);
        }
        catch (ChannelException error)
        {
            lifecycle.Monitor?.CountOverload(error);
            throw;
        }
        if (description.IsPrompt && session != null && lifecycle.IsCurrent(session))
            output.RequestPromptFlush();
    }

    public Task<R> CallAsync<R>(Message message, CancellationToken cancellation) =>
        StartCall<Unit, Unit, Unit, Unit, R>(message, cancellation).Result;

    public IUpload<I, E, R> Upload<I, E, R>(Message message, CancellationToken cancellation) =>
        StartCall<I, E, Unit, Unit, R>(message, cancellation);

    public IDownload<S, O, R> Download<S, O, R>(Message message, CancellationToken cancellation) =>
        StartCall<Unit, Unit, S, O, R>(message, cancellation);

    public IDuplexCall<I, E, S, O, R> StartDuplex<I, E, S, O, R>(
        Message message,
        CancellationToken cancellation
    ) => StartCall<I, E, S, O, R>(message, cancellation);

    private Outbound<I, E, S, O, R> StartCall<I, E, S, O, R>(
        Message message,
        CancellationToken cancellation
    )
    {
        VerifyOwner();
        using var callback = CallbackScope.Enter();
        var generation = lifecycle.Generation;
        var type = message.GetMessageType();
        var description = policy.DescribeRequest(type);
        var call = new Outbound<I, E, S, O, R>(sender.Store, type, cancellation);
        call.StartRequest(message, description, generation);
        return call;
    }

    private void VerifyOwner() => hub.VerifyOwner();

    public void BindDelivery<TStrategy, TOptions>(MessageType type, TOptions options)
        where TStrategy : class, IDeliveryStrategy<TOptions> =>
        delivery.Bind<TStrategy, TOptions>(lifecycle.GetSession(), type, options);

    public DeliveryStatus SubmitDelivery<T>(T message)
        where T : Message, ISnapshotMessage => delivery.Submit(lifecycle.GetSession(), message);

    public bool InvalidateDelivery(MessageType type, uint key) =>
        delivery.Invalidate(lifecycle.GetSession(), type, key);

    public void FlushDelivery() => delivery.Flush(lifecycle.GetSession());

    internal IDeliverySender<Message, MessageType> CreateDeliverySender() =>
        delivery.CreateSender();
}
