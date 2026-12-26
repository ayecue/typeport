#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Internal.Provider.Driver.Http;

internal sealed partial class Connection
    : IQueuingDriver,
        IStreamWindow,
        IRecordCapacity,
        IReadControl,
        IWriteNotifications
{
    private readonly object sync = new();
    private readonly Backlog backlog;
    private readonly Action<Connection> remove;
    private readonly CancellationTokenSource stop = new();
    private readonly HashSet<TaskCompletionSource<bool>> waiting = new();
    private IDriverReceiver? receiver;
    private PreparedTransport? owner;
    private bool closed;
    private bool notify;
    private bool capacityChanged;
    private bool paused;
    private bool posting;

    internal Connection(HttpMode mode, int limit, Action<Connection> remove)
    {
        Name = mode.Name;
        backlog = new Backlog(limit);
        this.remove = remove;
    }

    internal string Id { get; } = Headers.CreateId();
    internal CancellationToken Closed => stop.Token;
    internal long LastActivity { get; set; }
    internal int Requests { get; set; }
    public string Name { get; }
    public DriverRoles Roles => DriverRoles.Provider;
    public Capabilities Capabilities => Capabilities.Persistent;
    public WriteCompletion WriteCompletion => WriteCompletion.Untracked;
    public uint StreamWindow => HttpMode.StreamWindow;

    public byte[] GetRandomBytes() => Headers.CreateRandomBytes();

    public long QueuedBytes
    {
        get
        {
            lock (sync)
                return backlog.Outstanding;
        }
    }

    public RecordCapacity RecordCapacity
    {
        get
        {
            lock (sync)
                return backlog.Capacity;
        }
    }

    internal void Prepare(
        Hub hub,
        Action<Transport> configure,
        TransportOptions? options,
        ITransportSecurity? security,
        CancellationToken token
    )
    {
        token.ThrowIfCancellationRequested();
        var prepared = Transport.Prepare(hub, this, options, security);
        try
        {
            configure(prepared.Transport);
            if (prepared.Transport.EndReason != null)
                return;
            token.ThrowIfCancellationRequested();
            prepared.Start();
            lock (sync)
            {
                if (!closed)
                {
                    owner = prepared;
                    return;
                }
            }
        }
        catch
        {
            try
            {
                prepared.Dispose();
            }
            catch
            {
                // An OnShutdown callback must not replace the setup failure.
            }
            throw;
        }
        prepared.Dispose();
    }

    public void Start(IDriverReceiver receiver)
    {
        lock (sync)
        {
            if (closed || this.receiver != null)
                throw new InvalidOperationException("HTTP session unavailable");
            this.receiver = receiver ?? throw new ArgumentNullException(nameof(receiver));
        }
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        lock (sync)
        {
            if (closed || receiver == null)
                return Submission.Fail(ErrorCode.ConnectionLoss);
            if (backlog.TryAppend(record))
            {
                Signal();
                return Submission.Untracked;
            }
        }
        Dispose();
        return Submission.Fail(ErrorCode.Overload);
    }

    bool IWriteNotifications.TryRequestNotification()
    {
        lock (sync)
        {
            if (closed || backlog.Last == backlog.Acknowledged)
                return false;
            notify = true;
            // A cursor can advance between the writer's capacity check and this subscription.
            if (capacityChanged)
                NotifyCapacity();
            return true;
        }
    }

    internal bool TryAcknowledge(ulong cursor)
    {
        lock (sync)
        {
            if (cursor > backlog.Last)
                return false;
            if (backlog.Acknowledge(cursor))
                NotifyCapacity();
            return true;
        }
    }

    internal void HandOff(ulong sequence)
    {
        lock (sync)
            if (!closed && backlog.HandOff(sequence))
                NotifyCapacity();
    }

    private void NotifyCapacity()
    {
        capacityChanged = !notify;
        if (!notify)
            return;
        notify = false;
        receiver!.Hub.Post(receiver.ResumeWrites);
    }

    public void Dispose() => Close(false);

    internal void Close(bool disconnect = true)
    {
        PreparedTransport? prepared;
        IDriverReceiver? target;
        lock (sync)
        {
            if (closed)
                return;
            closed = true;
            prepared = owner;
            target = receiver;
            owner = null;
            receiver = null;
            backlog.Clear();
            Signal();
        }
        remove(this);
        if (disconnect && target != null)
        {
            target.PostDisconnect();
            if (prepared != null)
                target.Hub.Post(prepared.Dispose);
        }
        stop.Cancel();
    }
}
