namespace Typeport.Duplex.IO.Stream.Tests.Support.Streams;

/// <summary>Blocks each write and its disposal until the matching release, whatever the driver does.</summary>
internal sealed class BlockedStream : MemoryStream
{
    public SemaphoreSlim WriteStart { get; } = new(0);

    public SemaphoreSlim WriteRelease { get; } = new(0);

    public ManualResetEventSlim DisposeStart { get; } = new();

    public ManualResetEventSlim DisposeRelease { get; } = new();

    public override int Read(byte[] buffer, int offset, int count)
    {
        DisposeStart.Wait();
        return 0;
    }

    public override void Write(byte[] buffer, int offset, int count)
    {
        WriteStart.Release();
        WriteRelease.Wait();
    }

    protected override void Dispose(bool disposing)
    {
        DisposeStart.Set();
        DisposeRelease.Wait();
        base.Dispose(disposing);
    }
}
