#nullable enable
using System;
using Typeport.Duplex.Internal.IO.Worker;

namespace Typeport.Duplex.IO.Worker;

/// <summary>One transferable end of a managed pair. Disposing an unclaimed end closes the pair.</summary>
public sealed class WorkerPort : IDisposable
{
    public const int DefaultRecordLimit = 16 * 1024 * 1024;
    private readonly PortDriver driver;

    private WorkerPort(PortDriver driver) => this.driver = driver;

    public static (WorkerPort First, WorkerPort Second) CreatePair(
        int maxRecordBytes = DefaultRecordLimit
    )
    {
        if (maxRecordBytes <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxRecordBytes));
        var first = new PortDriver(maxRecordBytes);
        return (new WorkerPort(first), new WorkerPort(first.Peer));
    }

    /// <summary>Transfers ownership once, before the receiver starts.</summary>
    public IDriver Bind(Hub hub, WorkerAttachment attachment, WorkerAttachment? additional = null)
    {
        if (attachment == null)
            throw new ArgumentNullException(nameof(attachment));
        driver.Bind(hub, attachment.Combine(additional));
        return driver;
    }

    public PreparedTransport Prepare(
        Hub hub,
        WorkerAttachment attachment,
        WorkerAttachment? additional = null,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    )
    {
        var owner = Bind(hub, attachment, additional);
        try
        {
            return Transport.Prepare(hub, owner, options, security);
        }
        catch
        {
            owner.Dispose();
            throw;
        }
    }

    public static PreparedTransport PrepareHost(
        Hub hub,
        WorkerAttachment attachment,
        out WorkerPort peer,
        int maxRecordBytes = DefaultRecordLimit,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    )
    {
        var (local, remote) = CreatePair(maxRecordBytes);
        using (local)
        {
            peer = remote;
            return local.Prepare(hub, attachment, options: options, security: security);
        }
    }

    public void Dispose() => driver.CloseUnclaimed();
}
