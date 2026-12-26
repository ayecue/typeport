#nullable enable
using System;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class TransportCapacity
{
    private readonly Egress egress;
    private readonly IQueuingDriver? driver;
    private readonly TransportPublisher? metrics;

    public TransportCapacity(Egress egress, IDriver driver, TransportPublisher? metrics)
    {
        this.egress = egress;
        this.driver = driver as IQueuingDriver;
        this.metrics = metrics;
    }

    public bool QueriesDriver => driver != null;

    private long GetQueuedBytes()
    {
        if (driver == null)
            return 0;
        var bytes = driver.QueuedBytes;
        metrics?.RecordDriverBytes(bytes);
        return bytes;
    }

    public bool IsDriverFull() => GetQueuedBytes() >= DeliveryLimits.MaxBufferedBytes;

    public long GetOrderedBytes() =>
        Math.Min(GetQueuedBytes(), DeliveryLimits.MaxBufferedBytes) + egress.PendingBytes;
}
