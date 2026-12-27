#nullable enable
using System.Diagnostics;
using Typeport.Duplex.IO.Worker;

namespace Typeport.Duplex.Provider.Driver.Worker;

public static partial class ProviderWorkerDriver
{
    public static PreparedTransport PrepareProcess(
        Hub hub,
        ProcessStartInfo startInfo,
        TransportOptions? options = null,
        ITransportSecurity? security = null,
        WorkerAttachment? additional = null
    ) => Attachment.PrepareProcess(hub, startInfo, options, security, additional);

    public static PreparedTransport PrepareStdio(
        Hub hub,
        TransportOptions? options = null,
        ITransportSecurity? security = null,
        WorkerAttachment? additional = null
    ) => Attachment.PrepareStdio(hub, options, security, additional);
}
