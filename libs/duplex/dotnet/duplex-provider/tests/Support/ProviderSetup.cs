using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal static class ProviderSetup
{
    internal static byte[] EncodeUpdate(byte[] bytes, int start, int end)
    {
        var writer = new BinaryWriter();
        var key = SliceKey.CreateFromRoute(
            new SliceRoute(Role.Client, Tracking.Definition.ChannelId, Connection)
        );
        new BatchWriter(writer, BatchWriter.CoreMajor, 1).WriteFragment(
            key,
            bytes,
            start,
            end,
            end == bytes.Length
        );
        return writer.ToArray();
    }

    internal static CalculatorChannel CreateChannel(
        Transport transport,
        List<string> logs,
        IPayloadCodec? codec = null
    ) =>
        new(
            transport,
            new FixtureSetup.Logger(logs),
            new ChannelOptions { WithoutHealthCheck = true, Codec = codec }
        );

    internal static byte[] EncodeControl(Control control, uint connection = 0) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            connection,
            (_, encoder) => encoder.WriteControl(control)
        );

    internal static byte[] EncodeClose(uint connection = 1) =>
        EncodeControl(new Control(FrameKind.Close) { Reason = ErrorCode.Denial }, connection);

    internal static string Describe(Progress value, ushort minor = BinaryWriter.NewestMinor) =>
        $"Message(type {Progress.MessageType.Id}, id none, body {FixtureSetup.EncodeToHex(writer =>
        {
            writer.Minor = minor;
            ProgressCodec.Write(writer, value);
        })})";

    internal static byte[] EncodeRequest(uint id) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            1,
            (_, frames) => frames.WriteEncodedMessage(999, id, [])
        );

    internal static byte[] EncodeLog() =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            1,
            (_, frames) =>
                frames.WriteMessage(
                    Log.MessageType.Id,
                    null,
                    writer => LogCodec.Write(writer, new Log("hello"))
                )
        );

    internal static Progress CreateLargeProgress() =>
        FixtureSetup.CreateProgress(new(new string('x', 34_000)));

    internal static ProtocolDefinition CreatePeerProtocol(ProtocolDefinition source) =>
        new(
            source.Channel,
            source.ChannelId + 1,
            source.Version,
            source.Core,
            source.Versions.ToArray(),
            source.Messages.ToArray(),
            source.Security,
            [],
            requiredCapabilities: source.RequiredCapabilities
        );

    /// <summary>Buffers so much that the next control crosses the 64 KiB synchronous flush threshold.</summary>
    internal static void FillFlushBuffer(Hub hub, Transport transport, QueuingDriver driver)
    {
        var channel = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        driver.ReadFrames();
        channel.Send(new Notice(new string('x', 65_520)));
        Assert.Empty(driver.SentBatches);
    }

    internal static void SetWriteLimitAfterAck(QueuingDriver driver)
    {
        driver.OnRandom = () =>
        {
            // The first check after identity generation admits the Ack.
            driver.OnCapacity = () => driver.OnCapacity = () => driver.QueuedBytes = 16 << 20;
        };
    }
}
