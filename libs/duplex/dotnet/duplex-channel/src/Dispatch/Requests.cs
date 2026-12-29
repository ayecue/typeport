#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class RequestDispatch
{
    private readonly BodyReader reader;
    private readonly Router router;

    public RequestDispatch(BodyReader reader, Router router)
    {
        this.reader = reader;
        this.router = router;
    }

    public void Enqueue(
        EndpointDispatch dispatch,
        ActiveSession session,
        MessageType type,
        Frame frame,
        PooledBuffer? lease = null,
        MessageType? remoteType = null
    )
    {
        var job = new QueuedRequest(session.Exchanges, type, reader, frame, router, remoteType);
        job.Enqueue(dispatch, lease);
    }
}
