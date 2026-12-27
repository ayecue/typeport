using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Support;

public static class ChunkAssemblerFixture
{
    public const int ChunkLength = 4096;

    /// <summary>Covers array headers and the delegate of a call.</summary>
    public const int Overhead = 512;

    public static object[] AddAll(
        ChunkAssembler assembler,
        (byte[] Chunk, bool IsFinal)[] chunks,
        Func<byte[], int?> readLimit
    ) =>
        chunks
            .Select(chunk => assembler.Add(chunk.Chunk, chunk.IsFinal, readLimit))
            .Select(outcome =>
                outcome.Kind == ChunkOutcomeKind.Complete ? (object)outcome.Bytes! : outcome.Kind
            )
            .ToArray();
}
