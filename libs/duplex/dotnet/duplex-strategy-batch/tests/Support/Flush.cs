namespace Typeport.Duplex.Strategy.Batch.Tests;

/// <summary>Drives <see cref="BatchStrategy"/> against synthetic queues like a transport's egress.</summary>
internal sealed class Flush
{
    internal const int BatchBytes = BatchStrategy.MaxBatchBytes;
    internal const int MinFragmentBytes = BatchStrategy.MinFragmentBytes;

    private readonly MetadataQueues queues;
    private readonly List<OutboxGrant> grants = [];

    public Flush(params MetadataOutbox[] outboxes)
        : this(new BatchStrategy(), outboxes, custom: true) { }

    private Flush(BatchStrategy strategy, MetadataOutbox[] outboxes, bool custom)
    {
        _ = custom;
        Strategy = strategy;
        queues = new MetadataQueues(outboxes);
        Strategy.Begin(Enumerable.Range(0, outboxes.Length).ToArray(), queues);
    }

    public static Flush WithStrategy(BatchStrategy strategy, params MetadataOutbox[] outboxes) =>
        new(strategy, outboxes, custom: true);

    public BatchStrategy Strategy { get; }

    public List<OutboxGrant> PlanNext(bool consume = true)
    {
        if (!Strategy.Plan(queues, grants))
            return [];
        var copy = new List<OutboxGrant>(grants);
        if (consume)
        {
            foreach (var grant in copy)
                queues[grant.Outbox].Consume(grant.ByteBudget);
            Strategy.Commit(queues);
        }
        return copy;
    }

    public void Exclude(int outbox) => Strategy.Exclude(outbox);
}
