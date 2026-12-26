using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Bench;

/// <summary>Batches of a calculator client, encoded before a measurement starts.</summary>
internal static class ClientFrames
{
    private const int FragmentLength = 60_000;

    public static byte[] EncodeOpen() =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            0,
            (_, encoder) =>
                encoder.WriteControl(
                    new Control(FrameKind.Open)
                    {
                        Id = 7,
                        Core = new VersionNumber(1, 0),
                        Protocol = Calculation.Definition.Version,
                        Fingerprint = Calculation
                            .Definition.GetVersion(Calculation.Definition.Version.Minor)!
                            .Fingerprint,
                    }
                )
        );

    public static uint ReadConnection(byte[] acknowledgement)
    {
        var batch = BatchReader.CreateFromBytes(acknowledgement)!;
        var slice = batch.ReadNext()!.Value;
        var frame = new FrameReader(acknowledgement, slice.Start, slice.End).ReadNext()!;
        return frame.Control!.Connection;
    }

    public static byte[] EncodeLogs(uint connection, string text, int count) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            connection,
            (_, encoder) =>
            {
                for (var index = 0; index < count; index++)
                {
                    WriteLog(encoder, text);
                }
            }
        );

    public static byte[][] EncodeFragments(uint connection, string text)
    {
        var frame = FragmentSetup.EncodeFrame(encoder => WriteLog(encoder, text));
        var fragments = new List<byte[]>();
        for (var start = 0; start < frame.Length; start += FragmentLength)
        {
            fragments.Add(
                EncodeFragment(
                    connection,
                    frame,
                    start,
                    Math.Min(start + FragmentLength, frame.Length)
                )
            );
        }
        return fragments.ToArray();
    }

    private static byte[] EncodeFragment(uint connection, byte[] frame, int start, int end) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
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

    private static void WriteLog(FrameEncoder encoder, string text) =>
        encoder.WriteMessage(
            Log.MessageType.Id,
            null,
            writer => LogCodec.Write(writer, new Log(text))
        );
}
