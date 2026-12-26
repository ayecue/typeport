namespace Typeport.Duplex.Tests.Support;

internal sealed class Receiver : IDriverReceiver
{
    public Hub Hub { get; } = new();
    public int Resumed { get; private set; }
    public Action<byte[]>? Input { get; set; }

    public void Receive(byte[] record) => Input?.Invoke(record);

    public void CompleteWrite(ulong sequence) => throw new InvalidOperationException();

    public void ResumeWrites() => Resumed++;

    public void Disconnect(ErrorCode reason, FailureCategory? failure) =>
        throw new InvalidOperationException();

    public bool PostDisconnect(ErrorCode reason, FailureCategory? failure) =>
        throw new InvalidOperationException();

    public bool PostEndOfStream() => throw new InvalidOperationException();
}
