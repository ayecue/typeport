using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Support;

public static class ChunkAssemblerFixture
{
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
