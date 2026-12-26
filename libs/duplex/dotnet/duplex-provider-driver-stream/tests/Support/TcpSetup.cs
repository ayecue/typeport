using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.IO.Stream;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support;

internal static class TcpSetup
{
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

    /// <summary>Longer than the acceptor needs for the connections already made.</summary>
    internal static readonly TimeSpan SettleTime = TimeSpan.FromMilliseconds(200);

    internal static byte[] ReadBatch(NetworkStream stream)
    {
        var splitter = new Typecast.Stream.Read.RecordStream(
            Typecast.Binary.Envelope.LengthEnvelope.Instance
        );
        var receivedBatches = new List<byte[]>();
        var buffer = new byte[1];
        while (receivedBatches.Count == 0)
        {
            var count = stream.Read(buffer, 0, 1);
            if (count == 0)
            {
                throw new EndOfStreamException();
            }
            splitter.Process(buffer, count, receivedBatches.Add);
        }
        return receivedBatches[0];
    }

    internal static void WriteBatch(NetworkStream stream, byte[] batch)
    {
        var header = Typecast.Binary.Envelope.LengthEnvelope.Instance.CreateHeader(batch.Length);
        stream.Write(header);
        stream.Write(batch);
    }

    internal const int LargeNoteLength = 60_000;

    internal static Progress CreateLargeProgress() =>
        FixtureSetup.CreateProgress(new(new string('a', LargeNoteLength)));

    internal static TcpServer StartProvider(
        Hub hub,
        BlockingCollection<CalculatorChannel> channels,
        BlockingCollection<(Transport Transport, StreamDriver Driver)>? connections = null
    )
    {
        var provider = new TcpServer(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            (transport, driver) =>
            {
                channels.Add(
                    new CalculatorChannel(
                        transport,
                        new FixtureSetup.Logger([]),
                        new ChannelOptions { WithoutHealthCheck = true }
                    )
                );
                connections?.Add((transport, driver));
            }
        );
        provider.Start();
        return provider;
    }

    internal static TcpClient ConnectClient(IPEndPoint endpoint)
    {
        var client = new TcpClient { ReceiveTimeout = (int)WaitLimit.TotalMilliseconds };
        client.Connect(endpoint);
        return client;
    }

    internal static void OpenChannel(Transport transport) =>
        _ = new CalculatorChannel(transport, new FixtureSetup.Logger([]));

    internal static TcpClient Connect(TcpServer provider)
    {
        var client = ConnectClient(provider.Endpoint);
        var stream = client.GetStream();
        ReadBatch(stream);
        WriteBatch(stream, FixtureSetup.CreateOpenBatch());
        ReadBatch(stream);
        return client;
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

    internal static void AssertUnbound(IPEndPoint endpoint)
    {
        using var client = new TcpClient();
        var error = Assert.Throws<SocketException>(() => client.Connect(endpoint));
        Assert.Equal(SocketError.ConnectionRefused, error.SocketErrorCode);
    }

    internal static T TakeNext<T>(BlockingCollection<T> items) =>
        items.TryTake(out var item, WaitLimit)
            ? item
            : throw new TimeoutException($"no {typeof(T).Name} arrived");

    internal sealed class Logger(BlockingCollection<string> logTexts) : CalculatorRouter
    {
        public override void HandleLog(Log message) => logTexts.Add(message.Text);
    }
}
