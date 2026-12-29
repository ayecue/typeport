#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Typedef.Core.Validation;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Frames;

/// <summary>Stateless wire helpers for packed stream item frames.</summary>
internal static class StreamPack
{
    public static byte GetPackedKind(byte itemKind) =>
        itemKind == (byte)FrameKind.MessageItem
            ? (byte)FrameKind.MessageItems
            : (byte)FrameKind.ResponseItems;

    public static int GetSingleFrameLength(uint id, int bodyLength)
    {
        var payload = Varuint.GetLength(id) + bodyLength;
        return 1 + Varuint.GetLength((uint)payload) + payload;
    }

    public static int GetPackedFrameLength(uint id, int payloadBytes)
    {
        var payload = Varuint.GetLength(id) + 2 + payloadBytes;
        return 1 + Varuint.GetLength((uint)payload) + payload;
    }

    public static int WriteBulk<TState>(
        BinaryWriter writer,
        long limit,
        long maxFrame,
        byte itemKind,
        uint id,
        int maxCount,
        TState state,
        Func<TState, BinaryWriter, bool> writeNext,
        Action<TState> acceptItem,
        out Exception? deferredError,
        out int? frameStartOut
    )
    {
        deferredError = null;
        frameStartOut = null;
        var limitCount = Math.Min(maxCount, ushort.MaxValue);
        if (limitCount <= 0)
            return 0;

        var packCap = (int)Math.Min(maxFrame, FrameLayout.MaxPackedFrameBytes);
        var packedKind = GetPackedKind(itemKind);
        var frameStart = writer.Size;
        writer.WriteByte(packedKind);
        writer.WriteByte(0);
        writer.WriteU32(id);
        var countOffset = writer.Size;
        writer.WriteByte(0);
        writer.WriteByte(0);

        ushort count = 0;
        var firstBodyLength = 0;

        while (count < limitCount)
        {
            var itemStart = writer.Size;
            writer.WriteByte(0);
            var bodyStart = writer.Size;
            bool hasItem;
            try
            {
                hasItem = writeNext(state, writer);
                if (hasItem && writer.Size - bodyStart > limit)
                {
                    throw ChannelException.CreateInvalid(
                        new Violation(Array.Empty<uint>(), Requirement.Limit)
                    );
                }
            }
            catch (Exception error)
            {
                writer.Truncate(itemStart);
                if (count == 0)
                {
                    writer.Truncate(frameStart);
                    throw;
                }
                deferredError = error;
                break;
            }

            if (!hasItem)
            {
                writer.Truncate(itemStart);
                break;
            }

            var bodyLength = writer.Size - bodyStart;
            var itemLengthBytes = Varuint.GetLength((uint)bodyLength);
            var payloadAfterItem = (writer.Size - (frameStart + 2)) + (itemLengthBytes - 1);
            var totalAfterItem = 1 + Varuint.GetLength((uint)payloadAfterItem) + payloadAfterItem;
            if (count >= 1 && totalAfterItem > packCap)
            {
                writer.Truncate(itemStart);
                break;
            }

            writer.FinishLength(itemStart);
            if (count == 0)
                firstBodyLength = bodyLength;
            count++;
            acceptItem(state);
            if (totalAfterItem >= packCap || count == ushort.MaxValue)
                break;
        }

        if (count == 0)
        {
            writer.Truncate(frameStart);
            return 0;
        }

        if (count == 1)
        {
            var itemLengthBytes = Varuint.GetLength((uint)firstBodyLength);
            var bodySrc = countOffset + 2 + itemLengthBytes;
            writer.Buffer[frameStart] = itemKind;
            Buffer.BlockCopy(writer.Buffer, bodySrc, writer.Buffer, countOffset, firstBodyLength);
            writer.Truncate(countOffset + firstBodyLength);
            writer.FinishLength(frameStart + 1);
            frameStartOut = frameStart;
            return 1;
        }

        writer.Buffer[countOffset] = (byte)(count & 0xff);
        writer.Buffer[countOffset + 1] = (byte)(count >> 8);
        writer.FinishLength(frameStart + 1);
        frameStartOut = frameStart;
        return count;
    }
}
