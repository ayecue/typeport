namespace Typeport.Duplex.Strategy.Batch.Tests;

/// <summary>Queue view backed by synthetic outbox byte counters (no wire bytes).</summary>
internal sealed class MetadataOutbox(int pendingBytes, bool fragmenting = false)
{
    public int PendingBytes { get; private set; } = pendingBytes;

    public bool IsFragmenting { get; private set; } = fragmenting;

    public bool HasRuns => PendingBytes > 0;

    public void Consume(int bytes)
    {
        PendingBytes = Math.Max(0, PendingBytes - bytes);
        if (PendingBytes == 0)
            IsFragmenting = false;
    }
}

internal sealed class MetadataQueues(params MetadataOutbox[] outboxes) : IOrderedQueues
{
    public int Count => outboxes.Length;

    public bool HasRuns(int outbox) =>
        outbox >= 0 && outbox < outboxes.Length && outboxes[outbox].HasRuns;

    public int GetPendingBytes(int outbox) =>
        outbox >= 0 && outbox < outboxes.Length ? outboxes[outbox].PendingBytes : 0;

    public bool IsFragmenting(int outbox) =>
        outbox >= 0 && outbox < outboxes.Length && outboxes[outbox].IsFragmenting;

    public MetadataOutbox this[int index] => outboxes[index];
}
