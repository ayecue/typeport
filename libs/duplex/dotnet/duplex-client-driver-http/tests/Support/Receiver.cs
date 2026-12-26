namespace Typeport.Duplex.Tests.Support;

internal sealed class Receiver : IDriverReceiver
{
    public Hub Hub { get; } = new();
    public Action<byte[]>? Input { get; set; }
    public TaskCompletionSource<(ErrorCode Reason, FailureCategory? Category)> Failure { get; } =
        new(TaskCreationOptions.RunContinuationsAsynchronously);
    public TaskCompletionSource EndOfStream { get; } =
        new(TaskCreationOptions.RunContinuationsAsynchronously);

    public void Receive(byte[] record) => Input?.Invoke(record);

    public void CompleteWrite(ulong sequence) => throw new InvalidOperationException();

    public void ResumeWrites() { }

    public void Disconnect(ErrorCode reason, FailureCategory? failure) =>
        throw new InvalidOperationException();

    public bool PostDisconnect(ErrorCode reason, FailureCategory? failure) =>
        Failure.TrySetResult((reason, failure));

    public bool PostEndOfStream() => EndOfStream.TrySetResult();
}
