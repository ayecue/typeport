using Typeport.Duplex.Internal.IO.WebSocket;

namespace Typeport.Duplex.IO.WebSocket.Tests.Support;

/// <summary>A sender whose driver is the test.</summary>
internal sealed class SenderSetup
{
    public SenderSetup(int maxPendingBytes = WebSocketLimits.DefaultBytes)
    {
        Receiver = new RecordingReceiver(Hub);
        Sender = new RecordSender(
            Socket,
            new WebSocketLimits(maxPendingBytes: maxPendingBytes),
            TryEnd,
            (_, _) => TryEnd()
        );
    }

    public Hub Hub { get; } = new();

    public FakeSocket Socket { get; } = new();

    public RecordingReceiver Receiver { get; }

    public RecordSender Sender { get; }

    /// <summary>Another cause, such as the peer's Close, can end the driver while the hub submits a record.</summary>
    public bool HasEnded { get; set; }

    public int EndAttemptCount { get; private set; }

    public Submission Send(byte[] record, ulong sequence) =>
        Sender.Send(Receiver, record, sequence);

    private bool TryEnd()
    {
        EndAttemptCount++;
        if (HasEnded)
            return false;
        return HasEnded = true;
    }
}
