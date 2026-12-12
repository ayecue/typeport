#nullable enable
using System;

namespace Typeport.Typecast.Stream.Read;

public sealed class ChunkAssembler
{
    private byte[]? bytes;
    private int length;
    private bool hasRefusal;

    /// <summary>
    /// <paramref name="readLimit"/> returns the maximum record size from the first chunk, or <c>null</c> to refuse the
    /// record.
    /// </summary>
    public ChunkOutcome Add(byte[] chunk, bool isFinal, Func<byte[], int?> readLimit)
    {
        if (bytes == null && !hasRefusal)
        {
            var limit = readLimit(chunk);
            if (limit == null)
            {
                hasRefusal = true;
            }
            else
            {
                bytes = new byte[limit.Value];
            }
        }
        if (bytes == null || length + chunk.Length > bytes.Length)
        {
            bytes = null;
            length = 0;
            hasRefusal = !isFinal;
            return ChunkOutcome.Refusal;
        }
        Array.Copy(chunk, 0, bytes, length, chunk.Length);
        length += chunk.Length;
        if (!isFinal)
        {
            return ChunkOutcome.Incomplete;
        }
        var record = bytes.Length == length ? bytes : bytes.AsSpan(0, length).ToArray();
        Clear();
        return ChunkOutcome.CreateComplete(record);
    }

    public void Clear()
    {
        bytes = null;
        length = 0;
        hasRefusal = false;
    }
}
