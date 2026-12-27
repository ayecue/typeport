#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;

namespace Typeport.Typecast.Stream.Read;

public sealed class ChunkAssembler
{
    private readonly ArrayPool<byte>? pool;
    private List<(byte[] Array, int Length)>? filledBlocks;
    private byte[] block = Array.Empty<byte>();
    private int blockCapacity;
    private int blockStart;
    private int length;
    private int? limit;
    private bool hasRefusal;

    public ChunkAssembler()
        : this(null) { }

    public ChunkAssembler(ArrayPool<byte>? pool)
    {
        this.pool = pool;
    }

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

    /// <summary>
    /// Like <see cref="Add(ReadOnlySpan{byte}, bool, Func{int?})"/>, but when constructed with an
    /// <see cref="ArrayPool{T}"/>, returns a rented array segment when <see cref="ChunkOutcomeKind.Complete"/>
    /// (unless empty). The caller owns <paramref name="record"/> and must return <c>record.Array</c> to the pool
    /// when <c>record.Count &gt; 0</c>.
    /// </summary>
    public ChunkOutcomeKind AddRented(
        ReadOnlySpan<byte> chunk,
        bool isFinal,
        Func<int?> readLimit,
        out ArraySegment<byte> record
    )
    {
        record = default;
        if (limit == null && !hasRefusal)
        {
            limit = readLimit();
        }
        if (limit == null)
        {
            Refuse(isFinal);
            return ChunkOutcomeKind.Refusal;
        }
        var recordLimit = limit.Value;
        if (chunk.Length > recordLimit - length)
        {
            Refuse(isFinal);
            return ChunkOutcomeKind.Refusal;
        }
        if (!isFinal)
        {
            Append(chunk, recordLimit);
            return ChunkOutcomeKind.Incomplete;
        }
        record = CreateRentedRecord(chunk);
        Clear();
        return ChunkOutcomeKind.Complete;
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
        var capacity = blockStart + blockCapacity;
        if (requiredLength > capacity)
        {
            if (recordLimit - requiredLength <= requiredLength)
            {
                block = JoinBlocks(recordLimit, rentResult: pool != null);
                blockCapacity = pool != null ? block.Length : recordLimit;
                blockStart = 0;
            }
            else
            {
                var nextSize = Math.Max(requiredLength - capacity, capacity);
                var nextBlock = pool != null ? pool.Rent(nextSize) : new byte[nextSize];
                var nextCapacity = pool != null ? nextBlock.Length : nextSize;
                var unusedLength = capacity - length;
                if (capacity > 0)
                {
                    chunk[..unusedLength].CopyTo(block.AsSpan(length - blockStart));
                    filledBlocks ??= new List<(byte[] Array, int Length)>();
                    filledBlocks.Add((block, blockCapacity));
                }
                block = nextBlock;
                blockCapacity = nextCapacity;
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
        byte[] record;
        if (pool == null && blockStart == 0 && block.Length == recordLength)
        {
            record = block;
            block = Array.Empty<byte>();
            blockCapacity = 0;
        }
        else
        {
            record = JoinBlocks(recordLength, rentResult: false);
        }
        lastChunk.CopyTo(record.AsSpan(length));
        return record;
    }

    private ArraySegment<byte> CreateRentedRecord(ReadOnlySpan<byte> lastChunk)
    {
        if (pool == null)
        {
            var exact = CreateRecord(lastChunk);
            return new ArraySegment<byte>(exact, 0, exact.Length);
        }
        if (length == 0)
        {
            if (lastChunk.Length == 0)
            {
                return new ArraySegment<byte>(Array.Empty<byte>(), 0, 0);
            }
            var single = pool.Rent(lastChunk.Length);
            lastChunk.CopyTo(single);
            return new ArraySegment<byte>(single, 0, lastChunk.Length);
        }
        var recordLength = length + lastChunk.Length;
        byte[] record;
        if (blockStart == 0 && block.Length >= recordLength)
        {
            record = block;
            block = Array.Empty<byte>();
            blockCapacity = 0;
        }
        else
        {
            record = JoinBlocks(recordLength, rentResult: true);
        }
        lastChunk.CopyTo(record.AsSpan(length));
        return new ArraySegment<byte>(record, 0, recordLength);
    }

    private byte[] JoinBlocks(int capacity, bool rentResult)
    {
        var record = rentResult && pool != null ? pool.Rent(capacity) : new byte[capacity];
        if (filledBlocks != null)
        {
            var start = 0;
            foreach (var (filledBlock, filledLength) in filledBlocks)
            {
                Buffer.BlockCopy(filledBlock, 0, record, start, filledLength);
                start += filledLength;
                pool?.Return(filledBlock);
            }
            filledBlocks = null;
        }
        if (length > blockStart)
        {
            Buffer.BlockCopy(block, 0, record, blockStart, length - blockStart);
        }
        if (pool != null && block.Length > 0)
        {
            pool.Return(block);
        }
        block = Array.Empty<byte>();
        blockCapacity = 0;
        return record;
    }

    public void Clear()
    {
        if (pool != null)
        {
            if (filledBlocks != null)
            {
                foreach (var (filledBlock, _) in filledBlocks)
                {
                    pool.Return(filledBlock);
                }
            }
            if (block.Length > 0)
            {
                pool.Return(block);
            }
        }
        filledBlocks = null;
        block = Array.Empty<byte>();
        blockCapacity = 0;
        blockStart = 0;
        length = 0;
        limit = null;
        hasRefusal = false;
    }
}
