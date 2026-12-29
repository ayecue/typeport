using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal static class InvalidBatches
{
    private const uint UnknownChannel = 9999;

    /// <summary>A valid log, a slice for a missing channel, and a third slice that is only announced.</summary>
    public static byte[] EncodeTruncatedBatch()
    {
        var frames = new BinaryWriter();
        var encoder = new FrameEncoder(frames);
        encoder.WriteMessage(
            Log.MessageType.Id,
            null,
            writer => LogCodec.Write(writer, new Log("valid"))
        );
        var output = new BinaryWriter();
        var batch = new BatchWriter(output, BatchWriter.CoreMajor, 3);
        foreach (var channel in new[] { Calculation.Definition.ChannelId, UnknownChannel })
        {
            batch.WriteSlice(
                SliceKey.CreateFromRoute(new SliceRoute(Role.Client, channel, 1)),
                frames.Buffer,
                0,
                frames.Size,
                encoder.LastFrameStart!.Value
            );
        }
        return output.ToArray();
    }

    /// <summary>A message frame without its type.</summary>
    public static byte[] EncodeMalformedFrame() =>
        Encode(
            (writer, encoder) =>
                TestFrames.WriteRawFrame(writer, encoder, (uint)FrameKind.Message, [])
        );

    /// <summary>A readable frame whose log has no text.</summary>
    public static byte[] EncodeMalformedLog() =>
        Encode((_, encoder) => encoder.WriteEncodedMessage(Log.MessageType.Id, null, []));

    private static byte[] Encode(Action<BinaryWriter, FrameEncoder> write) =>
        TestFrames.Encode(Calculation.Definition.ChannelId, Role.Client, 1, write);
}
