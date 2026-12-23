using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.Driver.Stream.Tests.Support;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using static Typeport.Duplex.Driver.Stream.Tests.Support.TcpSetup;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Driver.Stream.Tests;

public class TcpTests
{
    [Fact]
    public void Should_preserve_record_boundaries_across_direct_and_queued_writes()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var client = new TcpClient { ReceiveTimeout = (int)WaitLimit.TotalMilliseconds };
        client.Connect((IPEndPoint)listener.LocalEndpoint);
        using var server = listener.AcceptTcpClient();
        using var driver = StreamDriver.CreateFromTcpClient(new Hub(), server);
        var expected = new MemoryStream();
        foreach (var size in new[] { 1, 127, 128, 2046, 2047, 16383, 16384, 16385, 32 })
        {
            var batch = new byte[size];
            Array.Fill(batch, (byte)size);
            expected.Write(Typecast.Binary.Envelope.LengthEnvelope.Instance.CreateHeader(size));
            expected.Write(batch);
            driver.Send(batch);
        }
        var received = new byte[expected.Length];
        client.GetStream().ReadExactly(received);
        Assert.Equal(expected.ToArray(), received);
    }

    [Fact]
    public void Should_serve_a_client_over_tcp()
    {
        var hub = new Hub();
        hub.Start();
        var logTexts = new BlockingCollection<string>();
        var closeReasons = new BlockingCollection<ErrorCode>();
        using var provider = new TcpProvider(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            driver =>
            {
                var channel = new CalculatorChannel(
                    driver.Transport,
                    new Logger(logTexts),
                    new ChannelOptions { WithoutHealthCheck = true }
                );
                channel.OnClose += closeReasons.Add;
            }
        );
        provider.Start();
        using var client = new TcpClient();
        client.Connect(provider.Endpoint);
        var stream = client.GetStream();
        var channelId = Calculation.Definition.ChannelId;

        var listen = TestFrames.Decode(ReadBatch(stream));
        WriteBatch(stream, FixtureSetup.CreateOpenBatch());
        var ack = TestFrames.Decode(ReadBatch(stream));
        var connection = uint.Parse(ack.Frames[0].Split("connection ")[1].Split(',')[0]);
        WriteBatch(
            stream,
            TestFrames.Encode(
                channelId,
                Role.Client,
                connection,
                (writer, encoder) =>
                {
                    var body = new BinaryWriter();
                    LogCodec.Write(body, new Log("over tcp"));
                    encoder.WriteEncodedMessage(Log.MessageType.Id, null, body.ToArray());
                }
            )
        );
        var log = logTexts.TryTake(out var text, WaitLimit) ? text : null;
        client.Close();
        var reason = closeReasons.TryTake(out var code, WaitLimit) ? code : (ErrorCode?)null;
        hub.Stop();

        Assert.Equal(["Listen"], listen.Frames);
        Assert.StartsWith("Ack(id 7, ", ack.Frames[0]);
        Assert.Equal("over tcp", log);
        Assert.Equal(ErrorCode.ConnectionLoss, reason);
    }

    [Fact]
    public void Should_serve_other_clients_while_one_stops_reading()
    {
        var hub = new Hub();
        hub.Start();
        var channels = new BlockingCollection<CalculatorChannel>();
        using var provider = StartProvider(hub, channels);
        using var stalledClient = Connect(provider);
        var stalledChannel = TakeNext(channels);
        using var client = Connect(provider);
        var channel = TakeNext(channels);
        var errorCodes = new BlockingCollection<ErrorCode>();
        hub.Post(() =>
        {
            try
            {
                // More than the 16 MiB limit and the buffers of both sockets.
                for (var count = 0; count < 1024; count++)
                {
                    stalledChannel.Send(CreateLargeProgress());
                }
            }
            catch (ChannelException error)
            {
                errorCodes.Add(error.Code);
            }
        });
        hub.Post(() => channel.Send(FixtureSetup.CreateProgress(default)));

        var received = TestFrames.Decode(ReadBatch(client.GetStream()));
        var errorCode = TakeNext(errorCodes);
        hub.Stop();

        Assert.Single(received.Frames);
        Assert.Equal(ErrorCode.Overload, errorCode);
    }

    [Fact]
    public void Should_not_block_on_small_batches_to_a_client_that_stops_reading()
    {
        var hub = new Hub();
        hub.Start();
        var channels = new BlockingCollection<CalculatorChannel>();
        var drivers = new BlockingCollection<StreamDriver>();
        using var provider = StartProvider(hub, channels, drivers);
        using var stalledClient = Connect(provider);
        var stalledChannel = TakeNext(channels);
        var stalledDriver = TakeNext(drivers);
        using var client = Connect(provider);
        var channel = TakeNext(channels);
        var queuedBytes = new BlockingCollection<long>();
        var update = FixtureSetup.CreateProgress(default);

        // One message per task results in one batch per message.
        void SendUntilQueued()
        {
            if (stalledDriver.QueuedBytes > 100_000)
            {
                channel.Send(update);
                queuedBytes.Add(stalledDriver.QueuedBytes);
                return;
            }
            stalledChannel.Send(update);
            hub.Post(SendUntilQueued);
        }

        hub.Post(SendUntilQueued);

        Assert.True(TakeNext(queuedBytes) > 100_000);
        Assert.Single(TestFrames.Decode(ReadBatch(client.GetStream())).Frames);
        hub.Stop();
    }

    [Fact]
    public void Should_write_sent_batches_before_closing()
    {
        var hub = new Hub();
        hub.Start();
        var channels = new BlockingCollection<CalculatorChannel>();
        var drivers = new BlockingCollection<StreamDriver>();
        using var provider = StartProvider(hub, channels, drivers);
        using var client = Connect(provider);
        var channel = TakeNext(channels);
        const int messageCount = 100;
        hub.Post(() =>
        {
            for (var count = 0; count < messageCount; count++)
            {
                channel.Send(CreateLargeProgress());
            }
            channel.Close();
            TakeNext(drivers).Dispose();
        });

        var stream = client.GetStream();
        var receivedLength = 0L;
        var buffer = new byte[64 * 1024];
        for (int count; (count = stream.Read(buffer)) > 0; )
        {
            receivedLength += count;
        }
        hub.Stop();

        Assert.True(receivedLength > messageCount * (long)LargeNoteLength);
    }

    [Fact]
    public void Should_close_while_a_write_waits_for_the_client()
    {
        var hub = new Hub();
        hub.Start();
        var channels = new BlockingCollection<CalculatorChannel>();
        var closeReasons = new BlockingCollection<ErrorCode>();
        using var provider = StartProvider(hub, channels);
        using var client = Connect(provider);
        var channel = TakeNext(channels);
        channel.OnClose += closeReasons.Add;
        hub.Post(() =>
        {
            for (var count = 0; count < 200; count++)
            {
                channel.Send(CreateLargeProgress());
            }
        });

        client.Client.Shutdown(SocketShutdown.Send);
        var hasClosed = closeReasons.TryTake(out var reason, WaitLimit);
        hub.Stop();

        Assert.True(hasClosed);
        Assert.Equal(ErrorCode.ConnectionLoss, reason);
    }
}
