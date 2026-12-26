#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Typecast.Stream.Read;

public sealed class ChunkAssembler
{
    private List<byte[]>? filledBlocks;
    private byte[] block = Array.Empty<byte>();
    private int blockStart;
    private int length;
    private int? limit;
    private bool hasRefusal;

    /// <summary>
    /// Copies <paramref name="chunk"/> so the caller can reuse its memory. On the first chunk of each record,
    /// <paramref name="readLimit"/> returns the maximum record size or <c>null</c> to refuse the record.
    /// </summary>
    public ChunkOutcome Add(byte[] chunk, bool isFinal, Func<byte[], int?> readLimit)
    {
        if (limit == null && !hasRefusal)
        {
            limit = readLimit(chunk);
        }
        // Reading Length throws for a null array. AsSpan() alone would pass an empty span.
        return limit == null
            ? Refuse(isFinal)
            : AddChunk(chunk.AsSpan(0, chunk.Length), limit.Value, isFinal);
    }

    /// <summary>
    /// Copies <paramref name="chunk"/> so the caller can reuse its memory. On the first chunk of each record,
    /// <paramref name="readLimit"/> returns the maximum record size or <c>null</c> to refuse the record.
    /// </summary>
    public ChunkOutcome Add(ReadOnlySpan<byte> chunk, bool isFinal, Func<int?> readLimit)
    {
        if (limit == null && !hasRefusal)
        {
            limit = readLimit();
        }
        return limit == null ? Refuse(isFinal) : AddChunk(chunk, limit.Value, isFinal);
    }

    private ChunkOutcome AddChunk(ReadOnlySpan<byte> chunk, int recordLimit, bool isFinal)
    {
        // The record's length never exceeds its limit, so this subtraction can't wrap as their sum could.
        if (chunk.Length > recordLimit - length)
        {
            return Refuse(isFinal);
        }
        if (!isFinal)
        {
            Append(chunk, recordLimit);
            return ChunkOutcome.Incomplete;
        }
        var record = CreateRecord(chunk);
        Clear();
        return ChunkOutcome.CreateComplete(record);
    }

    private ChunkOutcome Refuse(bool isFinal)
    {
        Clear();
        hasRefusal = !isFinal;
        return ChunkOutcome.Refusal;
    }

    /// <summary>
    /// Limits the capacity to twice the received bytes, because a first chunk can announce any limit. Another block
    /// doubles the capacity without copying the earlier ones. Once half the limit has arrived, one allocation covers
    /// the remainder.
    /// </summary>
    private void Append(ReadOnlySpan<byte> chunk, int recordLimit)
    {
        var requiredLength = length + chunk.Length;
        var capacity = blockStart + block.Length;
        if (requiredLength > capacity)
        {
            if (recordLimit - requiredLength <= requiredLength)
            {
                block = JoinBlocks(recordLimit);
                filledBlocks = null;
                blockStart = 0;
            }
            else
            {
                var nextBlock = new byte[Math.Max(requiredLength - capacity, capacity)];
                var unusedLength = capacity - length;
                if (capacity > 0)
                {
                    chunk[..unusedLength].CopyTo(block.AsSpan(length - blockStart));
                    filledBlocks ??= new List<byte[]>();
                    filledBlocks.Add(block);
                }
                block = nextBlock;
                blockStart = capacity;
                length = capacity;
                chunk = chunk[unusedLength..];
            }
        }
        chunk.CopyTo(block.AsSpan(length - blockStart));
        length = requiredLength;
    }

    private byte[] CreateRecord(ReadOnlySpan<byte> lastChunk)
    {
        if (length == 0)
        {
            return lastChunk.ToArray();
        }
        var recordLength = length + lastChunk.Length;
        var record =
            blockStart == 0 && block.Length == recordLength ? block : JoinBlocks(recordLength);
        lastChunk.CopyTo(record.AsSpan(length));
        return record;
    }

    private byte[] JoinBlocks(int capacity)
    {
        var record = new byte[capacity];
        if (filledBlocks != null)
        {
            var start = 0;
            foreach (var filledBlock in filledBlocks)
            {
                filledBlock.CopyTo(record, start);
                start += filledBlock.Length;
            }
        }
        Array.Copy(block, 0, record, blockStart, length - blockStart);
        return record;
    }

    public void Clear()
    {
        filledBlocks = null;
        block = Array.Empty<byte>();
        blockStart = 0;
        length = 0;
        limit = null;
        hasRefusal = false;
    }
}
