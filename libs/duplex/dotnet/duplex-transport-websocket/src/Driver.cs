#nullable enable
using System;
using System.Security.Cryptography;
using System.Threading;
using Typeport.Duplex.IO.WebSocket;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.Internal.IO.WebSocket;

/// <summary>
/// Carries one Duplex batch per binary message. The first cause ends it: a failure or the peer's Close, reported to the
/// receiver, a failed submission, a stop of the hub or its owner's disposal.
/// </summary>
internal sealed class WebSocketDriver
    : IQueuingDriver,
        IReadControl,
        IWriteNotifications,
        IRecordCapacity,
        IFailureReports
{
    private readonly SocketCloser closer;
    private readonly RecordReader reader;
    private readonly RecordSender sender;
    private IDriverReceiver? receiver;
    private CancellationTokenRegistration stopRegistration;
    private int endCount;

    public WebSocketDriver(
        Socket socket,
        WebSocketLimits limits,
        DriverRoles roles,
        SocketCloser closer
    )
    {
        this.closer = closer;
        Roles = roles;
        reader = new RecordReader(socket, limits, HandleEndOfStream, HandleFailure);
        sender = new RecordSender(socket, limits, TryFail, HandleFailure);
    }

    public string Name => "websocket";

    public DriverRoles Roles { get; }

    public Capabilities Capabilities => Capabilities.Persistent;

    public WriteCompletion WriteCompletion => WriteCompletion.Tracked;

    public long QueuedBytes => sender.PendingBytes;

    public RecordCapacity RecordCapacity => sender.GetCapacity();

    private bool HasEnded => Volatile.Read(ref endCount) > 0;

    public void Start(IDriverReceiver receiver)
    {
        if (receiver == null)
            throw new ArgumentNullException(nameof(receiver));
        if (this.receiver != null || HasEnded)
            throw new InvalidOperationException("the driver has already started or ended");
        this.receiver = receiver;
        // A hub that has begun to stop runs the callback here.
        stopRegistration = receiver.Hub.StopToken.Register(Dispose);
        if (HasEnded)
            stopRegistration.Dispose();
        else
            reader.Start(receiver);
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        if (receiver == null)
            return Submission.Fail(ErrorCode.ConnectionLoss);
        // The posted disconnect settles the record. Failing it here would drop the input posted before that.
        if (HasEnded)
            return Submission.Pending;
        return sender.Send(receiver, record, sequence);
    }

    public byte[] GetRandomBytes()
    {
        var bytes = new byte[16];
        using var generator = RandomNumberGenerator.Create();
        generator.GetBytes(bytes);
        return bytes;
    }

    public void PauseReading() => reader.SetPause(true);

    public void ResumeReading() => reader.SetPause(false);

    public bool TryRequestNotification() => sender.TryRequestNotification();

    /// <summary>
    /// Sends a Close frame after the pending record, from any thread and without blocking. The socket is released after
    /// the peer's Close frame, or after 5 seconds.
    /// </summary>
    public void Dispose()
    {
        if (!TryEnd())
            return;
        receiver?.PostDisconnect();
        closer.Close(sender.CloseAsync(), reader.Completion);
    }

    private void HandleEndOfStream()
    {
        if (!TryEnd())
            return;
        receiver!.PostEndOfStream();
        closer.Close(sender.CloseAsync(), reader.Completion);
    }

    private void HandleFailure(ErrorCode reason, FailureCategory failure)
    {
        if (!TryEnd())
            return;
        receiver!.PostDisconnect(reason, failure);
        closer.Abort();
    }

    private bool TryFail()
    {
        if (!TryEnd())
            return false;
        closer.Abort();
        return true;
    }

    private bool TryEnd()
    {
        if (Interlocked.Exchange(ref endCount, 1) != 0)
            return false;
        reader.Close();
        stopRegistration.Dispose();
        return true;
    }
}
