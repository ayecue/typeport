namespace Typeport.Duplex.IO.Worker.Tests;

internal sealed class Receiver : IDriverReceiver
{
    public Hub Hub { get; } = new();
    public List<byte[]> Records { get; } = [];
    public List<ulong> Completions { get; } = [];
    public int Notifications { get; private set; }
    public int Disconnects { get; private set; }
    public Action? OnReceive { get; set; }
    public Action<ulong>? OnCompletion { get; set; }

    public void Receive(byte[] record)
    {
        Assert.True(Hub.IsCurrent);
        Records.Add(record);
        OnReceive?.Invoke();
    }

    public void CompleteWrite(ulong sequence)
    {
        Assert.True(Hub.IsCurrent);
        Completions.Add(sequence);
        OnCompletion?.Invoke(sequence);
    }

    public void ResumeWrites()
    {
        Assert.True(Hub.IsCurrent);
        Notifications++;
    }

    public void Disconnect(
        ErrorCode reason = ErrorCode.ConnectionLoss,
        FailureCategory? failure = null
    )
    {
        Assert.True(Hub.IsCurrent);
        Disconnects++;
    }

    public bool PostDisconnect(
        ErrorCode reason = ErrorCode.ConnectionLoss,
        FailureCategory? failure = null
    ) => Hub.Post(() => Disconnect(reason, failure));

    public bool PostEndOfStream() => throw new NotSupportedException();
}
