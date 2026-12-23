using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;

namespace Typeport.Duplex.Driver.Stream.Tests.Support;

internal static class TcpSetup
{
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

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

    internal static TcpProvider StartProvider(
        Hub hub,
        BlockingCollection<CalculatorChannel> channels,
        BlockingCollection<StreamDriver>? drivers = null
    )
    {
        var provider = new TcpProvider(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            driver =>
            {
                channels.Add(
                    new CalculatorChannel(
                        driver.Transport,
                        new FixtureSetup.Logger([]),
                        new ChannelOptions { WithoutHealthCheck = true }
                    )
                );
                drivers?.Add(driver);
            }
        );
        provider.Start();
        return provider;
    }

    internal static TcpClient Connect(TcpProvider provider)
    {
        var client = new TcpClient { ReceiveTimeout = (int)WaitLimit.TotalMilliseconds };
        client.Connect(provider.Endpoint);
        var stream = client.GetStream();
        ReadBatch(stream);
        WriteBatch(stream, FixtureSetup.CreateOpenBatch());
        ReadBatch(stream);
        return client;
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
