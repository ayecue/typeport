#nullable enable
using System;
using System.Security.Cryptography;
using System.Threading;

namespace Typeport.Duplex.Internal.IO.Worker;

internal sealed class PortDriver
    : IQueuedBytes,
        IReadControl,
        IRecordCapacity,
        IWriteNotifications,
        IFailureReports
{
    // Both endpoints share the lock. Receiver callbacks run unlocked.
    private readonly object gate;
    private readonly int limit;
    private Hub? hub;
    private IDriverReceiver? receiver;
    private CancellationTokenRegistration stop;
    private bool closed;
    private bool paused;
    private bool scheduled;
    private bool notify;
    private byte[]? pending;
    private ulong sequence;

    internal PortDriver(int limit)
    {
        this.limit = limit;
        gate = new object();
        Peer = new PortDriver(this);
    }

    private PortDriver(PortDriver peer)
    {
        limit = peer.limit;
        gate = peer.gate;
        Peer = peer;
    }

    internal PortDriver Peer { get; }
    public string Name => "port";
    public DriverRoles Roles { get; private set; }
    public Capabilities Capabilities => Capabilities.Persistent;
    public WriteCompletion WriteCompletion => WriteCompletion.Tracked;

    public long QueuedBytes
    {
        get
        {
            lock (gate)
                return pending?.Length ?? 0;
        }
    }

    public RecordCapacity RecordCapacity
    {
        get
        {
            lock (gate)
                return new RecordCapacity(closed || pending != null ? 0 : limit, limit);
        }
    }

    internal void Bind(Hub owner, DriverRoles roles)
    {
        if (owner == null)
            throw new ArgumentNullException(nameof(owner));
        if (!owner.IsCurrent || owner.StopToken.IsCancellationRequested)
            throw new InvalidOperationException("Bind on the active hub owner.");
        lock (gate)
        {
            if (closed)
                throw new ObjectDisposedException(nameof(PortDriver));
            if (hub != null)
                throw new InvalidOperationException("The worker port already has an owner.");
            if (Peer.hub == owner)
                throw new InvalidOperationException("Worker ports require separate hubs.");
            hub = owner;
            Roles = roles;
        }

        var registration = owner.StopToken.Register(Dispose);
        lock (gate)
        {
            if (!closed)
            {
                stop = registration;
                return;
            }
        }
        registration.Dispose();
        throw new ObjectDisposedException(nameof(PortDriver));
    }

    public void Start(IDriverReceiver receiver)
    {
        if (receiver == null)
            throw new ArgumentNullException(nameof(receiver));
        var owner = receiver.Hub;
        lock (gate)
        {
            if (closed)
                throw new ObjectDisposedException(nameof(PortDriver));
            if (this.receiver != null || hub != owner || !owner.IsCurrent)
                throw new InvalidOperationException("Start once on the port's hub.");
            this.receiver = receiver;
            if (TrySchedule())
                return;
        }
        Dispose();
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        lock (gate)
        {
            if (receiver == null || !hub!.IsCurrent)
                return Submission.Fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
            if (pending != null || record.Length > limit)
                return Submission.Fail(ErrorCode.Overload, FailureCategory.Write);
            pending = record;
            this.sequence = sequence;
            if (Peer.TrySchedule())
                return Submission.Pending;
            pending = null;
        }
        Dispose();
        return Submission.Fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
    }

    public void PauseReading()
    {
        lock (gate)
            paused = true;
    }

    public void ResumeReading()
    {
        lock (gate)
        {
            paused = false;
            if (TrySchedule())
                return;
        }
        Dispose();
    }

    public bool TryRequestNotification()
    {
        lock (gate)
            return notify = pending != null;
    }

    private bool TrySchedule()
    {
        if (receiver == null || paused || scheduled || Peer.pending == null)
            return true;
        scheduled = true;
        return hub!.Post(Receive);
    }

    private void Receive()
    {
        IDriverReceiver target;
        byte[] record;
        lock (gate)
        {
            if (paused || receiver == null)
            {
                scheduled = false;
                return;
            }
            target = receiver;
            record = Peer.pending!;
        }
        try
        {
            target.Receive(record);
        }
        finally
        {
            // The slot stays occupied through the return post, even if a callback resumes reads.
            Peer.PostReceipt();
        }
    }

    private void PostReceipt()
    {
        lock (gate)
        {
            if (closed || hub!.Post(CompleteWrite))
                return;
        }
        Dispose();
    }

    private void CompleteWrite()
    {
        IDriverReceiver target;
        ulong writeSequence;
        bool resume;
        lock (gate)
        {
            if (receiver == null || pending == null)
                return;
            target = receiver;
            writeSequence = sequence;
            pending = null;
            Peer.scheduled = false;
            resume = notify;
            notify = false;
        }
        try
        {
            target.CompleteWrite(writeSequence);
        }
        finally
        {
            if (resume)
                NotifyCapacity(target);
        }
    }

    private void NotifyCapacity(IDriverReceiver target)
    {
        lock (gate)
        {
            if (closed)
                return;
        }
        target.ResumeWrites();
    }

    public byte[] GetRandomBytes()
    {
        var bytes = new byte[16];
        using var generator = RandomNumberGenerator.Create();
        generator.GetBytes(bytes);
        return bytes;
    }

    internal void CloseUnclaimed() => Close(onlyUnclaimed: true);

    public void Dispose() => Close(onlyUnclaimed: false);

    private void Close(bool onlyUnclaimed)
    {
        IDriverReceiver? local;
        IDriverReceiver? remote;
        lock (gate)
        {
            if (closed || (onlyUnclaimed && hub != null))
                return;
            local = Detach();
            remote = Peer.Detach();
        }
        try
        {
            Disconnect(local);
        }
        finally
        {
            Peer.Disconnect(remote);
        }
    }

    private void Disconnect(IDriverReceiver? target)
    {
        try
        {
            target?.PostDisconnect();
        }
        finally
        {
            stop.Dispose();
            stop = default;
        }
    }

    private IDriverReceiver? Detach()
    {
        closed = true;
        hub = null;
        pending = null;
        var target = receiver;
        receiver = null;
        return target;
    }
}
