#nullable enable
using Typeport.Duplex.IO.Worker;

namespace Typeport.Duplex.Provider.Driver.Worker;

public static partial class ProviderWorkerDriver
{
    public static WorkerAttachment Attachment { get; } = new(DriverRoles.Provider);

    public static PreparedTransport Prepare(
        Hub hub,
        WorkerPort port,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    ) => port.Prepare(hub, Attachment, options: options, security: security);

    public static PreparedTransport PrepareHost(
        Hub hub,
        out WorkerPort peer,
        int maxRecordBytes = WorkerPort.DefaultRecordLimit,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    ) => WorkerPort.PrepareHost(hub, Attachment, out peer, maxRecordBytes, options, security);
}
