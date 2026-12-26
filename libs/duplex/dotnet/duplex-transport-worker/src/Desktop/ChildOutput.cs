#nullable enable
using System;
using System.Diagnostics;
using System.IO;
using System.Threading;

namespace Typeport.Duplex.Internal.IO.Worker;

// The stream driver closes its pipes on the thread pool, including on EOF and failed preparation.
// Terminate the child before closing its stdout so an outstanding read cannot delay termination.
internal sealed class ChildOutput : System.IO.Stream
{
    private Process? child;

    internal ChildOutput(Process child) => this.child = child;

    private System.IO.Stream Output =>
        (child ?? throw new ObjectDisposedException(nameof(ChildOutput))).StandardOutput.BaseStream;

    public override bool CanRead => child != null;
    public override bool CanSeek => false;
    public override bool CanWrite => false;
    public override long Length => throw new NotSupportedException();
    public override long Position
    {
        get => throw new NotSupportedException();
        set => throw new NotSupportedException();
    }

    public override int Read(byte[] buffer, int offset, int count) =>
        Output.Read(buffer, offset, count);

    public override void Flush() { }

    public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();

    public override void SetLength(long value) => throw new NotSupportedException();

    public override void Write(byte[] buffer, int offset, int count) =>
        throw new NotSupportedException();

    protected override void Dispose(bool disposing)
    {
        if (disposing && Interlocked.Exchange(ref child, null) is Process process)
        {
            try
            {
                process.Kill();
            }
            catch (InvalidOperationException)
            {
                // The child can exit before the driver closes the pipes.
            }
            finally
            {
                using (process)
                    process.StandardOutput.Dispose();
            }
        }
        base.Dispose(disposing);
    }
}
