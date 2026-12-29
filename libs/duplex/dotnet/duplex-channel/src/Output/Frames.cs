#nullable enable
using Typeport.Duplex.Integration;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class FrameOutput
{
    // Codecs receive only this endpoint's scratch storage, never the transport's committed bytes.
    private readonly OutboxEncoder scratch = new(new BinaryWriter());

    public FrameOutput(EndpointRoute route)
    {
        Route = route;
        Retry = new CapacityRetry(route);
    }

    public EndpointRoute Route { get; }

    public CapacityRetry Retry { get; }

    public bool QueriesDriver => Route.QueriesDriver;

    public bool HasCapacity() => Route.HasCapacity();

    public void RequestPromptFlush() => Route.RequestPromptFlush();

    public void Release(uint connection) => Route.Release(connection);

    public bool TryBegin(
        uint connection,
        ushort minor,
        long maxMessage,
        out FrameTransaction frame
    ) => Route.TryBegin(connection, minor, maxMessage, true, scratch, out frame);

    public bool TryBeginControl(
        uint connection,
        ushort minor,
        bool waitsForTurn,
        out FrameTransaction frame
    ) => Route.TryBegin(connection, minor, long.MaxValue, waitsForTurn, scratch, out frame);
}
