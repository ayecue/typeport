using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientLoad
{
    private static readonly TimeSpan WarmUp = TimeSpan.FromSeconds(1);

    public static void Run(int port, string workload, int clients, double seconds)
    {
        var connections = Enumerable.Range(0, clients).Select(_ => new Connection(port)).ToArray();
        var requests = connections.Select(connection => connection.Encode("a short log line"));
        var pairs = connections.Zip(requests).ToArray();
        using var background = workload == "small" ? null : new Connection(port);
        var stop = false;
        var worker = new Thread(() => RunBackground(background!, workload, ref stop))
        {
            IsBackground = true,
        };
        if (background != null)
        {
            worker.Start();
        }
        var start = Stopwatch.GetTimestamp() + (long)(WarmUp.TotalSeconds * Stopwatch.Frequency);
        var end = start + (long)(seconds * Stopwatch.Frequency);
        var samples = new List<double>[clients];
        var threads = pairs
            .Select(
                (pair, index) =>
                    new Thread(
                        () => samples[index] = Measure(pair.First, pair.Second, start, end),
                        256 * 1024
                    )
            )
            .ToArray();
        foreach (var thread in threads)
        {
            thread.Start();
        }
        foreach (var thread in threads)
        {
            thread.Join();
        }
        Volatile.Write(ref stop, true);
        var sorted = samples.SelectMany(set => set).Order().ToArray();
        var minimumSampleCount = samples.Min(set => set.Count);
        Console.WriteLine(
            FormattableString.Invariant(
                $"{sorted.Length / seconds} {GetPercentile(sorted, 0.5)} {GetPercentile(sorted, 0.99)} {minimumSampleCount}"
            )
        );
    }

    private static double GetPercentile(double[] sorted, double quantile) =>
        sorted.Length == 0 ? double.NaN : sorted[(int)((sorted.Length - 1) * quantile)];

    private static List<double> Measure(Connection connection, byte[] request, long start, long end)
    {
        var samples = new List<double>();
        while (true)
        {
            var sent = Stopwatch.GetTimestamp();
            if (sent >= end || !connection.TryExchange(request, end - sent))
            {
                return samples;
            }
            var received = Stopwatch.GetTimestamp();
            if (sent >= start && received < end)
            {
                samples.Add(Stopwatch.GetElapsedTime(sent, received).TotalMilliseconds);
            }
        }
    }

    private static void RunBackground(Connection connection, string workload, ref bool stop)
    {
        try
        {
            if (workload == "unread")
            {
                // 32 MiB of unread replies exceed the capacity of the sockets' buffers.
                var request = connection.Encode(ClientServer.LargeReplyRequest);
                for (var index = 0; index < 560; index++)
                {
                    connection.Send(request);
                }
                Thread.Sleep(Timeout.Infinite);
            }
            var fragments = connection.EncodeLarge(new string('a', (4 << 20) - 64));
            while (!Volatile.Read(ref stop))
            {
                foreach (var fragment in fragments)
                {
                    connection.Send(fragment);
                }
                connection.Receive();
            }
        }
        catch (Exception error) when (error is IOException or ObjectDisposedException) { }
    }

    private sealed class Connection : IDisposable
    {
        private readonly TcpClient client = new() { NoDelay = true };
        private readonly System.IO.Stream stream;
        private readonly RecordStream batches = new(LengthEnvelope.Instance);
        private readonly Queue<byte[]> received = new();
        private readonly byte[] buffer = new byte[64 * 1024];
        private readonly ISecureSession? session = ClientNoise.CreateClient()?.CreateSession(1);
        private readonly uint connection;

        public Connection(int port)
        {
            client.Connect(IPAddress.Loopback, port);
            stream = ClientTls.Connect(client.GetStream());
            if (session != null)
            {
                Write(session.StartHandshake()!);
                session.TryReceive(ReceiveRecord(), out _, out var reply);
                Write(reply!);
            }
            Receive();
            Send(ClientFrames.EncodeOpen());
            connection = ClientFrames.ReadConnection(Receive());
        }

        public byte[] Encode(string text) => ClientFrames.EncodeLogs(connection, text, 1);

        public byte[][] EncodeLarge(string text) => ClientFrames.EncodeFragments(connection, text);

        public void Send(byte[] batch) => Write(session == null ? batch : session.Seal(batch));

        public byte[] Receive()
        {
            var received = ReceiveRecord();
            if (session == null)
            {
                return received;
            }
            return session.TryReceive(received, out var batch, out _) && batch != null
                ? batch
                : throw new InvalidDataException("the server sent a batch that isn't authentic");
        }

        private void Write(byte[] batch)
        {
            var header = LengthEnvelope.Instance.CreateHeader(batch.Length);
            var record = new byte[header.Length + batch.Length];
            header.CopyTo(record, 0);
            batch.CopyTo(record, header.Length);
            stream.Write(record);
        }

        private byte[] ReceiveRecord()
        {
            while (received.Count == 0)
            {
                var count = stream.Read(buffer);
                if (count == 0)
                {
                    throw new EndOfStreamException();
                }
                batches.Process(buffer, count, received.Enqueue);
            }
            return received.Dequeue();
        }

        public bool TryExchange(byte[] request, long remainingTicks)
        {
            client.ReceiveTimeout = Math.Max(1, (int)(remainingTicks * 1000 / Stopwatch.Frequency));
            try
            {
                Send(request);
                Receive();
                return true;
            }
            catch (IOException)
            {
                return false;
            }
        }

        public void Dispose() => client.Dispose();
    }
}
