using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO.Pipes;
using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Typecast.Binary.Envelope;

namespace Typeport.Duplex.IO.Stream.Tests.Support;

internal static class StreamSetup
{
    internal const DriverRoles BothRoles = DriverRoles.Client | DriverRoles.Provider;

    internal static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

    internal static byte[] Enclose(byte[] record) =>
        [.. LengthEnvelope.Instance.CreateHeader(record.Length), .. record];

    internal static Progress CreateLargeProgress() =>
        FixtureSetup.CreateProgress(new(new string('a', 60_000)));

    internal static (TcpClient Client, TcpClient Server) ConnectSockets()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var client = new TcpClient { ReceiveTimeout = (int)WaitLimit.TotalMilliseconds };
        client.Connect((IPEndPoint)listener.LocalEndpoint);
        return (client, listener.AcceptTcpClient());
    }

    internal static (System.IO.Stream Input, System.IO.Stream Output) CreatePipe()
    {
        var output = new AnonymousPipeServerStream(PipeDirection.Out);
        return (
            new AnonymousPipeClientStream(PipeDirection.In, output.ClientSafePipeHandle),
            output
        );
    }

    internal static bool IsClosedByServer(TcpClient client)
    {
        try
        {
            return client.Client.Receive(new byte[1]) == 0;
        }
        catch (SocketException error)
        {
            return error.SocketErrorCode == SocketError.ConnectionReset;
        }
    }

    internal static T TakeNext<T>(BlockingCollection<T> items) =>
        items.TryTake(out var item, WaitLimit)
            ? item
            : throw new TimeoutException($"no {typeof(T).Name} arrived");

    internal static void RunUntil(Hub hub, Func<bool> isComplete)
    {
        var elapsed = Stopwatch.StartNew();
        var spinner = new SpinWait();
        while (true)
        {
            hub.RunReadyWork();
            if (isComplete())
                return;
            Assert.True(elapsed.Elapsed < WaitLimit, "the hub did not finish in time");
            // Windows sleeps for about 16 ms, too long between the hundreds of writes that some tests wait for.
            spinner.SpinOnce(sleep1Threshold: -1);
        }
    }
}
