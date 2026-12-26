using Typeport.Typecast.Stream.Read;
using Typeport.Typecast.Stream.Tests.Support;

namespace Typeport.Typecast.Stream.Tests.Read;

public class ChunkSpanTests
{
    private const int ChunkLength = 4096;

    /// <summary>Covers array headers and the delegate of a call.</summary>
    private const int Overhead = 512;

    [Theory]
    [InlineData(int.MaxValue)]
    [InlineData(400)]
    [InlineData(210)]
    public void should_join_slices_of_an_input_the_caller_reuses(int limit)
    {
        const int Offset = 7;
        var assembler = new ChunkAssembler();
        var record = Enumerable.Range(0, 210).Select(index => (byte)index).ToArray();
        int[] ends = [3, 4, 9, 9, 40, 41, 100, 199, record.Length];
        var input = new byte[Offset + record.Length];
        var start = 0;
        byte[]? bytes = null;

        foreach (var end in ends)
        {
            Array.Fill(input, byte.MaxValue);
            record.AsSpan(start, end - start).CopyTo(input.AsSpan(Offset));
            bytes = assembler
                .Add(input.AsSpan(Offset, end - start), end == record.Length, () => limit)
                .Bytes;
            start = end;
        }
        Array.Clear(input);

        Assert.Equal(record, bytes!);
    }

    [Fact]
    public void should_copy_a_single_slice()
    {
        byte[] input = [9, 1, 2, 9];

        var record = new ChunkAssembler().Add(input.AsSpan(1, 2), true, () => 2).Bytes!;
        Array.Clear(input);

        Assert.Equal([1, 2], record);
    }

    [Fact]
    public void should_allocate_only_the_record_for_a_single_slice()
    {
        var assembler = new ChunkAssembler();
        var input = new byte[ChunkLength + 1];

        var allocated = AllocationMeter.Measure(
            assembler,
            () => assembler.Add(input.AsSpan(1), true, () => int.MaxValue)
        );

        Assert.InRange(allocated, ChunkLength, ChunkLength + Overhead);
    }

    [Fact]
    public void should_read_the_limit_once_per_record()
    {
        var assembler = new ChunkAssembler();
        var count = 0;
        int? ReadLimit()
        {
            count++;
            return count == 1 ? null : 2;
        }

        ReadOnlySpan<byte> input = [1, 2, 3];
        Assert.Equal(ChunkOutcomeKind.Refusal, assembler.Add(input, false, ReadLimit).Kind);
        Assert.Equal(ChunkOutcomeKind.Refusal, assembler.Add(input[..1], true, ReadLimit).Kind);
        Assert.Equal(1, count);

        assembler.Add(input[..1], false, ReadLimit);
        Assert.Equal([1, 2], assembler.Add(input[1..2], true, ReadLimit).Bytes!);
        Assert.Equal(2, count);

        Assert.Equal(ChunkOutcomeKind.Refusal, assembler.Add(input, true, ReadLimit).Kind);
        Assert.Equal([3], assembler.Add(input[2..], true, ReadLimit).Bytes!);
    }

    [Fact]
    public void should_join_arrays_and_slices()
    {
        var assembler = new ChunkAssembler();
        byte[] input = [1, 2, 3, 4];

        assembler.Add(new byte[] { 1 }, false, _ => 4);
        assembler.Add(input.AsSpan(1, 2), false, () => null);

        Assert.Equal(input, assembler.Add(new byte[] { 4 }, true, _ => null).Bytes!);
    }

    [Fact]
    public void should_accept_a_record_after_a_failed_limit()
    {
        var assembler = new ChunkAssembler();
        byte[] input = [1, 2];

        Assert.Throws<InvalidOperationException>(() =>
            assembler.Add(input.AsSpan(), false, () => throw new InvalidOperationException())
        );
        Assert.Throws<InvalidOperationException>(() =>
            assembler.Add(input, false, _ => throw new InvalidOperationException())
        );

        Assert.Equal(input, assembler.Add(input.AsSpan(), true, () => 2).Bytes!);
    }

    [Fact]
    public void should_reject_a_null_array()
    {
        var assembler = new ChunkAssembler();

        assembler.Add(new byte[] { 1 }, false, _ => 2);
        Assert.Throws<NullReferenceException>(() => assembler.Add(null!, true, _ => 2));

        Assert.Equal([1, 2], assembler.Add(new byte[] { 2 }, true, _ => null).Bytes!);
    }
}
