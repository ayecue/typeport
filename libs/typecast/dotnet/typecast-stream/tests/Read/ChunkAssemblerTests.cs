using Typeport.Typecast.Stream.Read;
using static Typeport.Typecast.Stream.Tests.Support.ChunkAssemblerFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class ChunkAssemblerTests
{
    [Fact]
    public void should_allocate_for_received_chunks_and_accept_a_short_final_chunk()
    {
        var assembler = new ChunkAssembler();
        var chunk = new byte[4096];
        var start = GC.GetAllocatedBytesForCurrentThread();
        var first = assembler.Add(chunk, false, _ => 8 * 1024 * 1024);
        var allocation = GC.GetAllocatedBytesForCurrentThread() - start;
        Assert.Equal(ChunkOutcomeKind.Incomplete, first.Kind);
        Assert.InRange(allocation, 0, 4 * chunk.Length);

        Array.Fill(chunk, (byte)7);
        for (var index = 0; index < 3; index++)
            assembler.Add(chunk, false, _ => throw new InvalidOperationException());
        var record = assembler.Add([9], true, _ => throw new InvalidOperationException()).Bytes!;
        Assert.Equal(4 * chunk.Length + 1, record.Length);
        Assert.Equal(new byte[chunk.Length], record[..chunk.Length]);
        Assert.Equal(Enumerable.Repeat((byte)7, 3 * chunk.Length), record[chunk.Length..^1]);
        Assert.Equal(9, record[^1]);
    }

    [Fact]
    public void should_join_the_chunks_of_a_record()
    {
        var outcomes = AddAll(
            new ChunkAssembler(),
            [([1, 2], false), ([3], false), ([4], true)],
            _ => 4
        );

        Assert.Equal(
            [ChunkOutcomeKind.Incomplete, ChunkOutcomeKind.Incomplete, new byte[] { 1, 2, 3, 4 }],
            outcomes
        );
    }

    [Fact]
    public void should_read_the_limit_from_only_the_first_chunk_of_each_record()
    {
        var firsts = new List<byte[]>();

        AddAll(
            new ChunkAssembler(),
            [([1], false), ([2], true), ([3], true)],
            first =>
            {
                firsts.Add(first);
                return 8;
            }
        );

        Assert.Equal(
            [
                [1],
                [3],
            ],
            firsts
        );
    }

    [Fact]
    public void should_drop_a_refused_record_up_to_its_last_chunk()
    {
        var outcomes = AddAll(
            new ChunkAssembler(),
            [([9], false), ([9], true), ([5], true)],
            first => first[0] == 9 ? null : 8
        );

        Assert.Equal(
            [ChunkOutcomeKind.Refusal, ChunkOutcomeKind.Refusal, new byte[] { 5 }],
            outcomes
        );
    }

    [Fact]
    public void should_drop_a_record_that_outgrows_its_limit_up_to_its_last_chunk()
    {
        var outcomes = AddAll(
            new ChunkAssembler(),
            [([1, 2], false), ([3, 4], false), ([5], true), ([6], true)],
            _ => 3
        );

        Assert.Equal(
            [
                ChunkOutcomeKind.Incomplete,
                ChunkOutcomeKind.Refusal,
                ChunkOutcomeKind.Refusal,
                new byte[] { 6 },
            ],
            outcomes
        );
    }

    [Fact]
    public void should_start_a_new_record_once_cleared()
    {
        var assembler = new ChunkAssembler();

        assembler.Add([1], false, _ => 8);
        assembler.Clear();

        Assert.Equal([2], assembler.Add([2], true, _ => 8).Bytes);
    }
}
