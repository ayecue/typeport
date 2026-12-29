using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Bench;

internal sealed class ClientFrameCodec
{
    private const uint OpenId = 7;
    private const int FragmentLength = 60_000;
    private static readonly VersionNumber Core = Integration.EndpointRegistration.CoreVersion;
    private static readonly uint Fingerprint = Calculation
        .Definition.GetVersion(Calculation.Definition.Version.Minor)!
        .Fingerprint;
    private readonly InboundAliasTable aliases = new();

    public static byte[] EncodeOpen() =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            0,
            (_, encoder) =>
                encoder.WriteControl(
                    new Control(FrameKind.Open)
                    {
                        Id = OpenId,
                        Core = Core,
                        Protocol = Calculation.Definition.Version,
                        Fingerprint = Fingerprint,
                    }
                )
        );

    public void ValidateListen(byte[] bytes)
    {
        if (ReadFrame(bytes, 0).Kind != FrameKind.Listen)
            throw new InvalidDataException(
                "Expected Listen before opening the calculator channel."
            );
    }

    public uint ReadConnection(byte[] acknowledgement)
    {
        var frame = ReadFrame(acknowledgement, 0);
        if (
            frame.Control is not { Kind: FrameKind.Ack, Id: OpenId, Connection: > 0 } ack
            || !ack.Core.Equals(Core)
            || !ack.Protocol.Equals(Calculation.Definition.Version)
            || ack.Fingerprint != Fingerprint
        )
            throw new InvalidDataException(
                $"Expected a matching calculator Ack, received {frame.Kind}."
            );
        return ack.Connection;
    }

    public void ValidateProgress(byte[] bytes, uint connection)
    {
        var frame = ReadFrame(bytes, connection);
        if (
            frame is not { Kind: FrameKind.Message, Id: null, Body: { } body }
            || frame.TypeId != Progress.MessageType.Id
            || ProgressCodec.Read(body).Phase != Phase.Active
            || body.UnreadLength != 0
        )
            throw new InvalidDataException("Expected an active Progress notification.");
    }

    private Frame ReadFrame(byte[] bytes, uint connection)
    {
        var batch = BatchReader.CreateFromBytes(bytes);
        var expected = new SliceRoute(Role.Provider, Calculation.Definition.ChannelId, connection);
        if (
            batch is not { Core: BatchWriter.CoreMajor }
            || batch.ReadNext() is not { } slice
            || batch.ReadNext() != null
            || aliases.GetRoute(slice.Key) is not { } route
            || !route.Equals(expected)
        )
            throw new InvalidDataException("Expected one slice for the calculator connection.");

        var reader = new FrameReader(bytes, slice.Start, slice.End)
        {
            ProtocolMinor = Calculation.Definition.Version.Minor,
        };
        var frame = reader.ReadNext();
        if (frame == null || reader.LastFrameLength != slice.End - slice.Start)
            throw new InvalidDataException("Expected exactly one frame in the calculator slice.");
        return frame;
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
