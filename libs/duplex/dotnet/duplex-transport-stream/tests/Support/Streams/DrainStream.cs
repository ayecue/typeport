using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Support.Streams;

/// <summary>Lets a test wait for the reader to exit while a submitted write is still blocked.</summary>
internal sealed class DrainStream(byte[] input) : MemoryStream
{
    public ManualResetEventSlim ReadStarted { get; } = new();
    public ManualResetEventSlim ReadRelease { get; } = new();
    public ManualResetEventSlim WriteStarted { get; } = new();
    public ManualResetEventSlim WriteRelease { get; } = new();
    public ManualResetEventSlim Closed { get; } = new();
    public Thread Reader { get; private set; } = null!;

    public override int Read(byte[] buffer, int offset, int count)
    {
        Reader = Thread.CurrentThread;
        ReadStarted.Set();
        if (!ReadRelease.Wait(WaitLimit))
            throw new TimeoutException();
        input.CopyTo(buffer, offset);
        return input.Length;
    }

    public override void Write(byte[] buffer, int offset, int count)
    {
        WriteStarted.Set();
        if (!WriteRelease.Wait(WaitLimit))
            throw new TimeoutException();
        base.Write(buffer, offset, count);
    }

    protected override void Dispose(bool disposing)
    {
        base.Dispose(disposing);
        Closed.Set();
    }
}
