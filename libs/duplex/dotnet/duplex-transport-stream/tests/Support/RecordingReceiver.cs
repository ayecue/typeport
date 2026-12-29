using System.Collections.Concurrent;

namespace Typeport.Duplex.IO.Stream.Tests.Support;

/// <summary>Records the calls of a driver without a transport.</summary>
internal sealed class RecordingReceiver(Hub hub) : IDriverReceiver
{
    public ConcurrentQueue<string> Events { get; } = new();

    public Hub Hub => hub;

    public Action? OnReceive { get; init; }

    public void Receive(byte[] record)
    {
        Events.Enqueue($"receive {record.Length}");
        OnReceive?.Invoke();
    }

    public void CompleteWrite(ulong sequence)
    {
        Assert.True(hub.IsCurrent);
        Events.Enqueue($"complete {sequence}");
    }

    public void ResumeWrites()
    {
        Assert.True(hub.IsCurrent);
        Events.Enqueue("resume");
    }

    public void Disconnect(ErrorCode reason, FailureCategory? failure) =>
        Events.Enqueue($"disconnect {failure}".TrimEnd());

    public bool PostDisconnect(ErrorCode reason, FailureCategory? failure) =>
        hub.Post(() => Disconnect(reason, failure));

    public bool PostEndOfStream() => hub.Post(() => Events.Enqueue("end"));
}
