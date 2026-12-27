#nullable enable
using System.Buffers;

namespace Typeport.Duplex.Integration;

/// <summary>
/// Reference-counted lease for an array rented from an <see cref="ArrayPool{T}"/>.
/// Owned and updated on the transport hub thread.
/// </summary>
public sealed class PooledBuffer
{
    private readonly ArrayPool<byte> pool;
    private byte[]? buffer;
    private int references = 1;

    public PooledBuffer(ArrayPool<byte> pool, byte[] buffer, int length)
    {
        this.pool = pool;
        this.buffer = buffer;
        Length = buffer.Length > length ? buffer.Length : length;
    }

    /// <summary>Retained backing array length, used for retention accounting.</summary>
    public int Length { get; }

    public void Retain()
    {
        if (buffer != null)
            references++;
    }

    public void Release()
    {
        if (buffer == null || --references != 0)
            return;
        var rented = buffer;
        buffer = null;
        pool.Return(rented);
    }
}
