#nullable enable
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Typecast.Binary.Errors;

namespace Typeport.Duplex.Internal.Network;

internal sealed class BatchRouter
{
    private readonly Hub hub;
    private readonly EndpointTable endpoints;
    private readonly TransportPublisher? metrics;
    private readonly InboundAliasTable aliases = new();

    public BatchRouter(Hub hub, EndpointTable endpoints, TransportPublisher? metrics)
    {
        this.hub = hub;
        this.endpoints = endpoints;
        this.metrics = metrics;
    }

    public void Clear() => aliases.Clear();

    public void Receive(byte[] batch)
    {
        var reader = BatchReader.CreateFromBytes(batch);
        if (reader == null)
        {
            metrics?.RecordInvalidBatch();
            return;
        }
        hub.BeginReceive();
        try
        {
            RouteBatch(batch, reader);
        }
        finally
        {
            hub.EndReceive();
        }
    }

    private void RouteBatch(byte[] batch, BatchReader reader)
    {
        for (; ; )
        {
            Slice? slice;
            try
            {
                slice = reader.ReadNext();
            }
            catch (DecodeException)
            {
                metrics?.RecordInvalidBatch();
                return;
            }
            if (slice == null)
            {
                return;
            }
            var route = aliases.GetRoute(slice.Value.Key);
            if (route == null)
            {
                metrics?.RecordUnroutedSlice();
                continue;
            }
            var local = route.Value.From == Role.Client ? Role.Provider : Role.Client;
            var endpoint = endpoints.Find(route.Value.Channel, local);
            if (endpoint == null)
            {
                metrics?.RecordUnroutedSlice();
                continue;
            }
            endpoint.Receive(
                new InboundSlice(batch, slice.Value, route.Value.Connection, reader.Core)
            );
        }
    }
}
