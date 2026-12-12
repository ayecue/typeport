#nullable enable
using System;

namespace Typeport.Typecast.Stream.Read;

public readonly struct ChunkOutcome
{
    private ChunkOutcome(ChunkOutcomeKind kind, byte[]? bytes)
    {
        Kind = kind;
        Bytes = bytes;
    }

    public static ChunkOutcome Incomplete => new(ChunkOutcomeKind.Incomplete, null);

    public static ChunkOutcome Refusal => new(ChunkOutcomeKind.Refusal, null);

    public ChunkOutcomeKind Kind { get; }

    /// <summary>The record, when <see cref="Kind"/> is <see cref="ChunkOutcomeKind.Complete"/>.</summary>
    public byte[]? Bytes { get; }

    public static ChunkOutcome CreateComplete(byte[] bytes) =>
        new(ChunkOutcomeKind.Complete, bytes);
}
