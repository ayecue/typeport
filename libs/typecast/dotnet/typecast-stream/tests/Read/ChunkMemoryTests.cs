using Typeport.Typecast.Stream.Read;
using Typeport.Typecast.Stream.Tests.Support;

namespace Typeport.Typecast.Stream.Tests.Read;

public class ChunkMemoryTests
{
    private const int ChunkLength = 4096;

    /// <summary>Covers array headers and the delegate of a call.</summary>
    private const int Overhead = 512;

    [Theory]
    [InlineData(1 << 20)]
    [InlineData(int.MaxValue)]
    public void should_allocate_for_the_first_chunk_instead_of_its_limit(int limit)
    {
        var assembler = new ChunkAssembler();
        byte[] chunk = [1, 2, 3, 4, 5];

        var allocated = AllocationMeter.Measure(
            assembler,
            () => assembler.Add(chunk, false, _ => limit)
        );

        Assert.InRange(allocated, 0, Overhead);
        Assert.Equal([1, 2, 3, 4, 5, 6], assembler.Add([6], true, _ => null).Bytes);
    }

    [Fact]
    public void should_join_single_byte_chunks_in_linear_memory()
    {
        var assembler = new ChunkAssembler();
        var chunks = Enumerable.Range(0, ChunkLength).Select(index => new[] { (byte)index });
        var record = chunks.SelectMany(chunk => chunk).ToArray();
        var pending = chunks.ToArray();
        byte[]? bytes = null;

        var allocated = AllocationMeter.Measure(
            assembler,
            () =>
            {
                for (var index = 0; index < pending.Length; index++)
                {
                    bytes = assembler
                        .Add(pending[index], index == pending.Length - 1, _ => int.MaxValue)
                        .Bytes;
                }
            }
        );

        Assert.Equal(record, bytes!);
        Assert.InRange(allocated, record.Length, record.Length * 4);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(9)]
    [InlineData(40)]
    public void should_allocate_at_most_twice_the_received_bytes(int count)
    {
        var assembler = new ChunkAssembler();
        var chunk = new byte[ChunkLength];

        var allocated = AllocationMeter.Measure(
            assembler,
            () =>
            {
                for (var index = 0; index < count; index++)
                {
                    assembler.Add(chunk, false, _ => int.MaxValue);
                }
            }
        );

        var received = ChunkLength * count;
        Assert.InRange(allocated, received, received * 2 + Overhead);
    }

    [Theory]
    [InlineData(int.MaxValue)]
    [InlineData(400)]
    [InlineData(210)]
    public void should_join_chunks_of_different_lengths(int limit)
    {
        var assembler = new ChunkAssembler();
        var record = Enumerable.Range(0, 210).Select(index => (byte)index).ToArray();
        int[] ends = [3, 4, 9, 9, 40, 41, 100, 199];
        for (var repetition = 0; repetition < 2; repetition++)
        {
            var start = 0;
            foreach (var end in ends)
            {
                assembler.Add(record[start..end], false, _ => limit);
                start = end;
            }

            Assert.Equal(record, assembler.Add(record[start..], true, _ => null).Bytes!);
        }
    }

    [Fact]
    public void should_allocate_the_limit_once_half_the_record_has_arrived()
    {
        var assembler = new ChunkAssembler();
        var chunk = new byte[ChunkLength];
        var limit = ChunkLength * 4 + 1;
        byte[]? bytes = null;

        var allocated = AllocationMeter.Measure(
            assembler,
            () =>
            {
                for (var count = 0; count < 4; count++)
                {
                    assembler.Add(chunk, false, _ => limit);
                }
                bytes = assembler.Add([9], true, _ => null).Bytes;
            }
        );

        var expected = ChunkLength * 2 + limit;
        Assert.Equal([.. new byte[ChunkLength * 4], 9], bytes!);
        Assert.InRange(allocated, expected, expected + Overhead);
    }

    [Fact]
    public void should_allocate_only_the_record_length_for_a_final_chunk()
    {
        var assembler = new ChunkAssembler();
        var chunk = new byte[ChunkLength];
        byte[]? bytes = null;

        var allocated = AllocationMeter.Measure(
            assembler,
            () =>
            {
                assembler.Add(chunk, false, _ => int.MaxValue);
                assembler.Add(chunk, false, _ => null);
                bytes = assembler.Add([9], true, _ => null).Bytes;
            }
        );

        var expected = ChunkLength * 2 + ChunkLength * 2 + 1;
        Assert.Equal([.. new byte[ChunkLength * 2], 9], bytes!);
        Assert.InRange(allocated, expected, expected + Overhead);
    }

    [Theory]
    [InlineData(ChunkLength - 1)]
    [InlineData(-1)]
    public void should_refuse_a_chunk_over_the_limit_without_allocating(int limit)
    {
        var assembler = new ChunkAssembler();
        var chunk = new byte[ChunkLength];
        ChunkOutcomeKind? kind = null;

        var allocated = AllocationMeter.Measure(
            assembler,
            () => kind = assembler.Add(chunk, false, _ => limit).Kind
        );

        Assert.Equal(ChunkOutcomeKind.Refusal, kind);
        Assert.InRange(allocated, 0, Overhead);
        Assert.Equal(ChunkOutcomeKind.Refusal, assembler.Add([1], true, _ => 1).Kind);
        Assert.Equal([2], assembler.Add([2], true, _ => 1).Bytes);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(int.MaxValue)]
    public void should_keep_the_record_when_the_caller_reuses_its_chunk(int limit)
    {
        var assembler = new ChunkAssembler();
        byte[] chunk = [1];
        var isFinal = limit == 1;

        var outcome = assembler.Add(chunk, isFinal, _ => limit);
        chunk[0] = 2;
        if (!isFinal)
        {
            outcome = assembler.Add(chunk, true, _ => null);
        }
        chunk[0] = 3;

        Assert.Equal(isFinal ? [1] : [1, 2], outcome.Bytes!);
    }

    [Fact]
    public void should_accept_empty_chunks()
    {
        var assembler = new ChunkAssembler();

        Assert.Equal(ChunkOutcomeKind.Incomplete, assembler.Add([], false, _ => 0).Kind);
        Assert.Equal([], assembler.Add([], true, _ => null).Bytes!);
        Assert.Equal(ChunkOutcomeKind.Refusal, assembler.Add([1], true, _ => 0).Kind);
    }
}
