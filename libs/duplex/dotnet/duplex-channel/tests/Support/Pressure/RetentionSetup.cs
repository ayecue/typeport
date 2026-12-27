using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.Tests.Support;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests.Pressure;

internal sealed class RetentionSetup
{
    private const uint UnknownKind = FrameLayout.KindMask;
    internal const int PaddingBytes = 64 * 1024;
    internal const int MaxSharedBytes = 256 * 1024;
    internal const int PauseAboveBytes = 1024 * 1024;
    internal const int FullDriverBytes = 1 << 24;

    internal readonly Hub hub = TransportSetup.CreateHub(() => 0);
    internal readonly Handlers handlers = new();
    internal readonly ControlledDriver driver = new();
    internal readonly Transport transport;
    internal readonly CalculatorChannel channel;
    internal readonly RecordTracker records;

    internal RetentionSetup()
    {
        transport = new Transport(hub, driver);
        channel = new CalculatorChannel(
            transport,
            handlers,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        records = new RecordTracker(transport);
    }

    internal Frame Enqueue(byte[] record, int start, int end)
    {
        var frame = new Frame(FrameKind.Message) { Body = new BinaryReader(record, start, end) };
        transport.Order.Enqueue(() => { }, frame);
        return frame;
    }

    internal List<string> ReadFrames()
    {
        var reader = new TestFrames.Reader();
        return driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(slice => slice.Frames)
            .Where(frame => !frame.StartsWith("MessageCredit("))
            .ToList();
    }

    internal static byte[] Encode(
        Action<Typeport.Typecast.Binary.Write.BinaryWriter, FrameEncoder> write
    ) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            FragmentSetup.Connection,
            write
        );

    /// <summary>Starts with a frame that this version ignores.</summary>
    internal static byte[] EncodeLogs(int paddingBytes, params string[] texts) =>
        Encode(
            (writer, encoder) =>
            {
                TestFrames.WriteRawFrame(writer, encoder, UnknownKind, new byte[paddingBytes]);
                foreach (var text in texts)
                    WriteLog(encoder, text);
            }
        );

    internal static byte[] EncodeLargeLogs(int recordBytes)
    {
        var texts = Enumerable
            .Repeat(new string('a', 60_000), (recordBytes - 30_000) / 61_000)
            .ToArray();
        // The remainder is long enough for its own length to take as many bytes as that of the estimate.
        const int estimate = 30_000;
        return EncodeLogs(estimate + recordBytes - EncodeLogs(estimate, texts).Length, texts);
    }

    internal static byte[] EncodeRequest(int paddingBytes, uint id) =>
        Encode(
            (writer, encoder) =>
            {
                TestFrames.WriteRawFrame(writer, encoder, UnknownKind, new byte[paddingBytes]);
                WriteRequest(encoder, id);
            }
        );

    internal static void WriteRequest(FrameEncoder encoder, uint id) =>
        encoder.WriteMessage(
            Add.MessageType.Id,
            id,
            writer => AddCodec.Write(writer, new Add(2, 3))
        );

    internal static void WriteLog(FrameEncoder encoder, string text) =>
        encoder.WriteMessage(
            Log.MessageType.Id,
            null,
            writer => LogCodec.Write(writer, new Log(text))
        );

    internal static byte[] EncodeLog(string text) =>
        FragmentSetup.EncodeFrame(encoder => WriteLog(encoder, text));

    internal static void WriteFragment(
        Typeport.Typecast.Binary.Write.BinaryWriter writer,
        FrameEncoder encoder,
        byte[] frame,
        int start,
        int end
    )
    {
        var ends = end == frame.Length ? FrameLayout.LastPiece : (byte)0;
        byte[] payload = [ends, .. frame[start..end]];
        TestFrames.WriteRawFrame(writer, encoder, (uint)FrameKind.Fragment, payload);
    }
}
