#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Internal.Provider.Driver.Http;

internal sealed partial class Connection
    : IQueuedBytes,
        IStreamWindow,
        IRecordCapacity,
        IReadControl,
        IWriteNotification
{
    [Flags]
    private enum State : byte
    {
        None = 0,
        IsClosed = 1 << 0,
        IsPaused = 1 << 1,
        IsPosting = 1 << 2,
        NotificationRequest = 1 << 3,
        CapacityChange = 1 << 4,
    }

    private readonly object sync = new();
    private readonly Backlog backlog;
    private readonly Action<Connection> remove;
    private readonly CancellationTokenSource stop = new();
    private readonly HashSet<TaskCompletionSource<bool>> pending = new();
    private IDriverReceiver? receiver;
    private PreparedTransport? owner;
    private State state;
    private bool IsClosed => (state & State.IsClosed) != 0;

    internal Connection(HttpMode mode, int limit, Action<Connection> remove)
    {
        Name = mode.Name;
        backlog = new Backlog(limit);
        this.remove = remove;
    }

    internal string Id { get; } = Headers.CreateId();
    internal CancellationToken CloseToken => stop.Token;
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
                return backlog.PendingHandoffBytes;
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
        var instance = Transport.Prepare(hub, this, options, security);
        try
        {
            configure(instance.Transport);
            if (instance.Transport.EndReason != null)
                return;
            token.ThrowIfCancellationRequested();
            instance.Start();
            lock (sync)
            {
                if (!IsClosed)
                {
                    owner = instance;
                    return;
                }
            }
        }
        catch
        {
            try
            {
                instance.Dispose();
            }
            catch
            {
                // An OnShutdown callback must not replace the setup failure.
            }
            throw;
        }
        instance.Dispose();
    }

    public void Start(IDriverReceiver receiver)
    {
        lock (sync)
        {
            if (IsClosed || this.receiver != null)
                throw new InvalidOperationException("HTTP session unavailable");
            this.receiver = receiver ?? throw new ArgumentNullException(nameof(receiver));
        }
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        lock (sync)
        {
            if (IsClosed || receiver == null)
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

    bool IWriteNotification.TryRequestNotification()
    {
        lock (sync)
        {
            if (IsClosed || backlog.Last == backlog.Ackd)
                return false;
            UpdateCapacityNotification(State.NotificationRequest);
            return true;
        }
    }

    internal bool TryAcknowledge(ulong cursor)
    {
        lock (sync)
        {
            if (cursor > backlog.Last)
                return false;
            if (backlog.Ack(cursor))
                UpdateCapacityNotification(State.CapacityChange);
            return true;
        }
    }

    internal void HandOff(ulong sequence)
    {
        lock (sync)
            if (!IsClosed && backlog.HandOff(sequence))
                UpdateCapacityNotification(State.CapacityChange);
    }

    private void UpdateCapacityNotification(State signal)
    {
        // A cursor can advance between the writer's capacity check and its subscription.
        const State ready = State.NotificationRequest | State.CapacityChange;
        state |= signal;
        if ((state & ready) != ready)
            return;
        state &= ~ready;
        receiver!.Hub.Post(receiver.ResumeWrites);
    }

    public void Dispose() => Close(false);

    internal void Close(bool disconnect = true)
    {
        PreparedTransport? previousOwner;
        IDriverReceiver? target;
        lock (sync)
        {
            if (IsClosed)
                return;
            state |= State.IsClosed;
            previousOwner = owner;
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
            if (previousOwner != null)
                target.Hub.Post(previousOwner.Dispose);
        }
        stop.Cancel();
    }
}
