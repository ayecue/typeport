#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class QueuedRequest : IExchangeFactory, ICapacityWork
{
    private readonly ExchangeStore store;
    private readonly MessageType type;
    private readonly BodyReader reader;
    private readonly Frame frame;
    private readonly Router router;
    private readonly Inbound request;

    public QueuedRequest(
        ExchangeStore store,
        MessageType type,
        BodyReader reader,
        Frame frame,
        Router router
    )
    {
        this.store = store;
        this.type = type;
        this.reader = reader;
        this.frame = frame;
        this.router = router;
        request = (Inbound)store.Settings.Codec.GetExchange(type).CreateRequest(this);
    }

    public object Create<I, E, S, O, R>() =>
        new Inbound<I, E, S, O, R>(store, type, frame.Id!.Value);

    public void Enqueue(EndpointDispatch dispatch, PooledBuffer? lease = null)
    {
        store.Add(request);
        dispatch.Enqueue(this, frame, lease: lease);
        request.RecordActivity();
    }

    private bool IsCurrent =>
        !request.IsEnded && store.IsWritable && store.FindRequest(request.Id) == request;

    public bool RequiresCapacity => !type.HasStream && IsCurrent;

    public void Dispatch()
    {
        store.ReleaseInput();
        if (IsCurrent)
            request.Dispatch(reader, frame.Body!, router);
    }

    public void Reject(ErrorCode reason)
    {
        store.ReleaseInput();
        if (IsCurrent)
            request.Reject(reason);
    }
}
