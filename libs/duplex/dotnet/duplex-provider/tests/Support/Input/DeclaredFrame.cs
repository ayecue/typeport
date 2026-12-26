using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

/// <summary>A frame whose header declares more bytes than it contains.</summary>
internal static class DeclaredFrame
{
    internal const int FrameLength = 1 << 20;
    internal const int MaxFirstFragmentAllocation = 64 * 1024;
    internal const uint UnknownKind = 0x7f;

    public static byte[] Encode(uint kind, int length, params byte[] content)
    {
        var writer = new BinaryWriter();
        writer.WriteByte((byte)kind);
        writer.WriteLength(length);
        writer.WriteRaw(content);
        return writer.ToArray();
    }

    /// <summary>Adds a Ping because the last frame of a slice omits its length.</summary>
    public static byte[] EncodeBeforePing(byte[] frame, uint connection) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            connection,
            (writer, encoder) =>
            {
                writer.WriteRaw(frame);
                encoder.WriteControl(new Control(FrameKind.Ping));
            }
        );
}
