#nullable enable
using Typeport.Duplex.Internal.Frames;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Integration;

public static class FrameLayout
{
    public const byte LastFrame = 0x80;
    public const byte KindMask = 0x7f;
    public const uint DeclaredFailure = 0;
    public const byte LastPiece = 1;
    public const int MaxPackedFrameBytes = 64 * 1024;

    /// <summary>A declared length alone can reach <see cref="int.MaxValue"/>, so its end needs a wider type.</summary>
    public static long ReadEnd(BinaryReader reader, byte head)
    {
        long length = (head & LastFrame) == 0 ? reader.ReadLength() : reader.UnreadLength;
        return length + reader.Offset;
    }

    public static uint GetMessageKey(uint typeId, bool hasId) => typeId * 2 + (hasId ? 1u : 0u);

    public static long GetNotificationLength(uint typeId, int bodyLength)
    {
        var length = (long)bodyLength + Varuint.GetLength(GetMessageKey(typeId, false));
        return 1 + Varuint.GetLength((uint)length) + length;
    }

    public static bool IsControl(FrameKind kind) =>
        kind >= FrameKind.Listen && kind <= FrameKind.Close;

    public static bool IsStable(FrameKind kind) =>
        kind == FrameKind.Listen || kind == FrameKind.Open || kind == FrameKind.Refuse;

    public static bool HasKnownKind(uint kind) => kind <= (uint)FrameKind.MessageItems;
}
