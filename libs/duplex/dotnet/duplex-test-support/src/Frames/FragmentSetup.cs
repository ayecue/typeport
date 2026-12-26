using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Sensor.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

internal static class FragmentSetup
{
    public const uint Connection = 1;
    public const int FirstFragmentLength = 5;

    public static void Open(Transport transport, ProtocolDefinition definition) =>
        transport.Receive(
            TestFrames.Encode(
                definition.ChannelId,
                Role.Client,
                0,
                (_, encoder) => encoder.WriteControl(CreateOpen(definition))
            )
        );

    public static Control CreateOpen(ProtocolDefinition definition) =>
        new Control(FrameKind.Open)
        {
            Core = new VersionNumber(1, 0),
            Protocol = definition.Version,
            Fingerprint = definition.GetVersion(definition.Version.Minor)!.Fingerprint,
        };

    public static byte[] EncodeFrame(Action<FrameEncoder> write)
    {
        var writer = new BinaryWriter();
        write(new FrameEncoder(writer));
        return writer.ToArray();
    }

    public static byte[] EncodeFragment(
        byte[] frame,
        int start,
        int end,
        uint connection = Connection,
        ProtocolDefinition? definition = null
    ) =>
        TestFrames.Encode(
            (definition ?? Calculation.Definition).ChannelId,
            Role.Client,
            connection,
            (writer, encoder) =>
            {
                var payload = new byte[end - start + 1];
                payload[0] = end == frame.Length ? FrameLayout.LastPiece : (byte)0;
                Array.Copy(frame, start, payload, 1, end - start);
                TestFrames.WriteRawFrame(writer, encoder, (uint)FrameKind.Fragment, payload);
            }
        );

    public static byte[] EncodeSilence() =>
        TestFrames.Encode(
            Sensor.Provider.Sensor.Definition.ChannelId,
            Role.Client,
            Connection,
            (_, encoder) =>
                encoder.WriteMessage(
                    Silence.MessageType.Id,
                    null,
                    writer => SilenceCodec.Write(writer, new Silence())
                )
        );

    internal sealed class LogRecorder(List<string> names) : CalculatorRouter
    {
        public override void HandleLog(Log message) => names.Add("log");
    }

    internal sealed class SilenceRecorder(List<string> names) : StationRouter
    {
        public override void HandleSilence(Silence message) => names.Add("silence");
    }
}
