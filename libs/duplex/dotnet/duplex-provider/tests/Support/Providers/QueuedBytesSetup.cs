using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using Typeport.Typedef.Core.Values;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public abstract class QueuedBytesSetup
{
    private protected const int MaxBufferedBytes = 16 * 1024 * 1024;
    private protected const long CapacityRetryMilliseconds = 10;

    private protected readonly Hub hub;
    private protected long now;

    private protected QueuedBytesSetup() => hub = TransportSetup.CreateHub(() => now);

    private protected TrackerChannel ConnectTracker(
        QueuingDriver driver,
        ushort? minor = null,
        TransportOptions? options = null,
        IChannelObserverFactory? observer = null
    )
    {
        driver.Transport = new Transport(hub, driver, options: options);
        var channel = new TrackerChannel(
            driver.Transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true, Observer = observer }
        );
        hub.RunReadyWork();
        driver.Transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition, minor));
        hub.RunReadyWork();
        return channel;
    }

    private protected static Status CreateStatus(int value, uint entityId = 0) =>
        new($"status {value}", entityId);

    private protected static string DescribeStatus(Status status)
    {
        var body = FixtureSetup.EncodeToHex(writer => StatusCodec.Write(writer, status));
        return $"Message(type {Status.MessageType.Id}, id none, body {body})";
    }

    private protected static Progress CreateNotification(int index) =>
        FixtureSetup.CreateProgress(new Optional<string?>($"notification {index}"));

    private protected static string DescribeNotification(int index)
    {
        var body = FixtureSetup.EncodeToHex(writer =>
            ProgressCodec.Write(writer, CreateNotification(index))
        );
        return $"Message(type {Progress.MessageType.Id}, id none, body {body})";
    }

    private protected static byte[] CreateLogBatch(CalculatorChannel channel) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) =>
            {
                var body = new BinaryWriter();
                LogCodec.Write(body, new Log("adding"));
                encoder.WriteEncodedMessage(Log.MessageType.Id, null, body.ToArray());
            }
        );

    private protected static byte[] CreateRequestBatch(
        CalculatorChannel channel,
        uint exchangeId
    ) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) =>
            {
                var body = new BinaryWriter();
                AddCodec.Write(body, new Add(1, 2));
                encoder.WriteEncodedMessage(Add.MessageType.Id, exchangeId, body.ToArray());
            }
        );

    // Unknown messages require an immediate rejection even when unary dispatch waits for capacity.
    private protected static byte[] CreateUnknownRequests(
        CalculatorChannel channel,
        uint first,
        uint count
    ) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) =>
            {
                for (uint offset = 0; offset < count; offset++)
                    encoder.WriteEncodedMessage(100, first + offset, []);
            }
        );

    private protected static byte[] CreateControlBatch(
        CalculatorChannel channel,
        Control control
    ) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) => encoder.WriteControl(control)
        );

    private protected CalculatorChannel CreateChannel(
        QueuingDriver driver,
        CalculatorRouter? router = null,
        long? maxMessage = null
    )
    {
        driver.Transport = new Transport(hub, driver);
        return new CalculatorChannel(
            driver.Transport,
            router ?? new FixtureSetup.Logger([]),
            new ChannelOptions { WithoutHealthCheck = true, MaxMessage = maxMessage }
        );
    }

    private protected CalculatorChannel Connect(
        QueuingDriver driver,
        CalculatorRouter? router = null
    )
    {
        var channel = CreateChannel(driver, router);
        hub.RunReadyWork();
        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        return channel;
    }
}
