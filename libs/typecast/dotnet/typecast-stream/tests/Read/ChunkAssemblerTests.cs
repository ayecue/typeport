using Typeport.Typecast.Stream.Read;
using static Typeport.Typecast.Stream.Tests.Support.ChunkAssemblerFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class ChunkAssemblerTests
{
    [Fact]
    public void ShouldJoinTheChunksOfARecord()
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
    public void ShouldReadTheLimitFromOnlyTheFirstChunkOfEachRecord()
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
    public void ShouldDropARefusedRecordUpToItsLastChunk()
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
    public void ShouldDropARecordThatOutgrowsItsLimitUpToItsLastChunk()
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
    public void ShouldStartANewRecordOnceCleared()
    {
        var assembler = new ChunkAssembler();

        assembler.Add([1], false, _ => 8);
        assembler.Clear();

        Assert.Equal([2], assembler.Add([2], true, _ => 8).Bytes);
    }
}
