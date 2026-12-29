namespace Typeport.Duplex.IO.WebSocket.Tests.Support;

internal sealed class RecordingReceiver(Hub hub) : IDriverReceiver
{
    public Hub Hub => hub;

    public List<byte[]> ReceivedRecords { get; } = [];

    public List<ulong> CompletedWrites { get; } = [];

    /// <summary>Each end of the transport in order. A clean end of the stream has neither value.</summary>
    public List<(ErrorCode? Reason, FailureCategory? Failure)> Ends { get; } = [];

    public int ResumeCount { get; private set; }

    public void Receive(byte[] record)
    {
        Assert.True(hub.IsCurrent);
        ReceivedRecords.Add(record);
    }

    public void CompleteWrite(ulong sequence)
    {
        Assert.True(hub.IsCurrent);
        CompletedWrites.Add(sequence);
    }

    public void ResumeWrites() => ResumeCount++;

    public void Disconnect(ErrorCode reason, FailureCategory? failure) =>
        Ends.Add((reason, failure));

    public bool PostDisconnect(ErrorCode reason, FailureCategory? failure) =>
        hub.Post(() => Disconnect(reason, failure));

    public bool PostEndOfStream() => hub.Post(() => Ends.Add((null, null)));
}
