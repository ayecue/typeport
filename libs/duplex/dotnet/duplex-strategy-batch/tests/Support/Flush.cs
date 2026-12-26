namespace Typeport.Duplex.Strategy.Batch.Tests;

/// <summary>Plans and commits batches of the outboxes like a transport's writer.</summary>
internal sealed class Flush(params MetadataOutbox[] outboxes)
{
    internal const int BatchBytes = BatchPlanner<string>.FlushBytes;
    internal const int MinFragmentBytes = 16 * 1024;

    public BatchPlanner<string> Planner { get; } = new();

    public List<PlannedSlice<string>> CommitNext()
    {
        Planner.Plan(outboxes);
        foreach (var slice in Planner.Slices)
            outboxes[slice.Outbox].Commit(slice);
        return [.. Planner.Slices];
    }
}
