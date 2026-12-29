using System.Buffers;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Read;

public class ChunkPooledTests
{
    private sealed class TrackingPool : ArrayPool<byte>
    {
        public int Rented { get; private set; }
        public int Returned { get; private set; }

        public override byte[] Rent(int minimumLength)
        {
            Rented++;
            return Shared.Rent(minimumLength);
        }

        public override void Return(byte[] array, bool clearArray = false)
        {
            Returned++;
            Shared.Return(array, clearArray);
        }
    }

    [Fact]
    public void should_return_all_intermediate_and_final_buffers_when_rented()
    {
        var pool = new TrackingPool();
        var assembler = new ChunkAssembler(pool);
        var total = 128 * 1024;
        var expected = new byte[total];
        for (var i = 0; i < total; i++)
        {
            expected[i] = (byte)(i * 31);
        }

        var chunkSize = 4096;
        ArraySegment<byte> record = default;
        for (var offset = 0; offset < total; offset += chunkSize)
        {
            var isFinal = offset + chunkSize >= total;
            var kind = assembler.AddRented(
                expected.AsSpan(offset, chunkSize),
                isFinal,
                () => total,
                out record
            );
            Assert.Equal(isFinal ? ChunkOutcomeKind.Complete : ChunkOutcomeKind.Incomplete, kind);
        }

        Assert.Equal(expected, record.AsSpan().ToArray());
        Assert.Equal(pool.Rented - 1, pool.Returned);
        pool.Return(record.Array!);
        Assert.Equal(pool.Rented, pool.Returned);
    }

    [Fact]
    public void should_return_all_buffers_on_refusal_and_clear()
    {
        var pool = new TrackingPool();
        var assembler = new ChunkAssembler(pool);
        var chunk = new byte[4096];

        Assert.Equal(
            ChunkOutcomeKind.Incomplete,
            assembler.AddRented(chunk, false, () => 6000, out _)
        );
        Assert.True(pool.Rented > 0);
        Assert.Equal(ChunkOutcomeKind.Refusal, assembler.AddRented(chunk, true, () => 6000, out _));
        Assert.Equal(pool.Rented, pool.Returned);

        Assert.Equal(
            ChunkOutcomeKind.Incomplete,
            assembler.AddRented(chunk, false, () => 6000, out _)
        );
        assembler.Clear();
        Assert.Equal(pool.Rented, pool.Returned);
    }
}
