#nullable enable
using System;
using System.Net.Sockets;
using System.Threading;

namespace Typeport.Duplex.Internal.IO.Stream;

internal sealed class StreamPair
{
    public StreamPair(System.IO.Stream input, System.IO.Stream output, Socket? socket = null)
    {
        Input = input ?? throw new ArgumentNullException(nameof(input));
        Output = output ?? throw new ArgumentNullException(nameof(output));
        Socket = socket;
    }

    public System.IO.Stream Input { get; }

    public System.IO.Stream Output { get; }

    /// <summary>Null if the streams may block when they close.</summary>
    public Socket? Socket { get; }

    public bool HasSeparateOutput => !ReferenceEquals(Input, Output);

    /// <summary>Closing a socket is prompt. Another stream may block, which neither the hub nor its pair must wait for.</summary>
    public void Close()
    {
        if (Socket != null)
        {
            Close(Input);
            return;
        }
        ThreadPool.QueueUserWorkItem(_ => Close(Output));
        if (HasSeparateOutput)
            ThreadPool.QueueUserWorkItem(_ => Close(Input));
    }

    private static void Close(System.IO.Stream stream)
    {
        try
        {
            stream.Dispose();
        }
        catch (Exception)
        {
            // The connection has ended, and an unhandled exception on a pool thread would end the process.
        }
    }
}
