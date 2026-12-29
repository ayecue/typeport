namespace Typeport.Duplex.IO.Stream.Tests.Support.Streams;

/// <summary>Throws from one operation. Its other reads block until its disposal.</summary>
internal sealed class FailingStream(StreamOperation operation, Exception error) : MemoryStream
{
    public FailingStream(StreamOperation operation)
        : this(operation, new IOException(operation.ToString())) { }

    public ManualResetEventSlim DisposeStart { get; } = new();

    public override int Read(byte[] buffer, int offset, int count)
    {
        ThrowIf(StreamOperation.Read);
        DisposeStart.Wait();
        return 0;
    }

    public override void Write(byte[] buffer, int offset, int count) =>
        ThrowIf(StreamOperation.Write);

    public override void Flush() => ThrowIf(StreamOperation.Flush);

    protected override void Dispose(bool disposing)
    {
        DisposeStart.Set();
        ThrowIf(StreamOperation.Dispose);
        base.Dispose(disposing);
    }

    private void ThrowIf(StreamOperation current)
    {
        if (current == operation)
            throw error;
    }
}
