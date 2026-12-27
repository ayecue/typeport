#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex;

/// <summary>Shared channel operations. A role owns activation and its handshake policy.</summary>
public abstract class DuplexChannel : IObservedChannel
{
    private readonly EndpointHandle endpoint;

    protected DuplexChannel(EndpointHandle endpoint) => this.endpoint = endpoint;

    public uint? Connection => endpoint.Connection;
    public VersionNumber? Version => endpoint.Version;
    public ErrorCode? CloseReason => endpoint.CloseReason;
    public Health Health => endpoint.Health;

    IChannelObserver? IObservedChannel.Observer => endpoint.Observer;

    public abstract event Action<ActiveConnection>? OnAck;

    public event Action<ErrorCode>? OnEnd
    {
        add => endpoint.OnEnd += value;
        remove => endpoint.OnEnd -= value;
    }

    public event Action<ErrorCode>? OnClose
    {
        add => endpoint.OnClose += value;
        remove => endpoint.OnClose -= value;
    }

    public event Action<Health>? OnHealth
    {
        add => endpoint.OnHealth += value;
        remove => endpoint.OnHealth -= value;
    }

    public void Close(ErrorCode reason = ErrorCode.ClosedChannel) => endpoint.Close(reason);

    public void RunHealthCheck() => endpoint.RunHealthCheck();

    public void Send(Message message) => endpoint.Send(message);

    public void SendPrompt(Message message) => endpoint.SendPrompt(message);

    protected Task<R> CallAsync<R>(Message message, CancellationToken cancellation) =>
        endpoint.CallAsync<R>(message, cancellation);

    protected IUpload<I, E, R> Upload<I, E, R>(Message message, CancellationToken cancellation) =>
        endpoint.Upload<I, E, R>(message, cancellation);

    protected IDownload<S, O, R> Download<S, O, R>(
        Message message,
        CancellationToken cancellation
    ) => endpoint.Download<S, O, R>(message, cancellation);

    protected IDuplexCall<I, E, S, O, R> StartDuplex<I, E, S, O, R>(
        Message message,
        CancellationToken cancellation
    ) => endpoint.StartDuplex<I, E, S, O, R>(message, cancellation);

    public void BindDelivery<TStrategy, TOptions>(MessageType type, TOptions options)
        where TStrategy : class, Strategy.IDeliveryStrategy<TOptions> =>
        endpoint.BindDelivery<TStrategy, TOptions>(type, options);

    public Strategy.DeliveryStatus SubmitDelivery<T>(T message)
        where T : Message, ISnapshotMessage => endpoint.SubmitDelivery(message);

    public bool InvalidateDelivery(MessageType type, uint key) =>
        endpoint.InvalidateDelivery(type, key);

    public void FlushDelivery() => endpoint.FlushDelivery();

    protected Strategy.IDeliverySender<Message, MessageType> CreateDeliverySender() =>
        endpoint.CreateDeliverySender();
}
