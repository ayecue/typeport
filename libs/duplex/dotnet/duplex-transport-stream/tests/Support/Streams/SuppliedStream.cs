namespace Typeport.Duplex.IO.Stream.Tests.Support.Streams;

/// <summary>Reads the supplied bytes, then blocks until its disposal or <see cref="End"/>.</summary>
internal sealed class SuppliedStream(byte[] bytes, int maxRead = int.MaxValue) : System.IO.Stream
{
    private byte[] input = bytes;
    private readonly object syncRoot = new();
    private int position;
    private bool isAtEnd;
    private bool isDisposed;

    public int ReadBytes => Volatile.Read(ref position);

    public bool IsDisposed => Volatile.Read(ref isDisposed);

    public override bool CanRead => true;

    public override bool CanSeek => false;

    public override bool CanWrite => true;

    public override long Length => throw new NotSupportedException();

    public override long Position
    {
        get => throw new NotSupportedException();
        set => throw new NotSupportedException();
    }

    public void Append(byte[] added)
    {
        lock (syncRoot)
        {
            input = [.. input, .. added];
            Monitor.PulseAll(syncRoot);
        }
    }

    public void End()
    {
        lock (syncRoot)
        {
            isAtEnd = true;
            Monitor.PulseAll(syncRoot);
        }
    }

    public override int Read(byte[] buffer, int offset, int count)
    {
        lock (syncRoot)
        {
            while (position == input.Length && !isAtEnd && !isDisposed)
                Monitor.Wait(syncRoot);
            ObjectDisposedException.ThrowIf(isDisposed, this);
            var length = Math.Min(Math.Min(count, maxRead), input.Length - position);
            Array.Copy(input, position, buffer, offset, length);
            position += length;
            return length;
        }
    }

    public override void Write(byte[] buffer, int offset, int count) { }

    public override void Flush() { }

    public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();

    public override void SetLength(long value) => throw new NotSupportedException();

    protected override void Dispose(bool disposing)
    {
        lock (syncRoot)
        {
            isDisposed = true;
            Monitor.PulseAll(syncRoot);
        }
        base.Dispose(disposing);
    }
}
