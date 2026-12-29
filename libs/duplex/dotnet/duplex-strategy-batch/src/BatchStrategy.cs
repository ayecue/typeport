#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Strategy.Batch;

public sealed class BatchStrategy : IOrderedStrategy
{
    public const int MaxBatchBytes = 64 * 1024;
    public const int MinFragmentBytes = 16 * 1024;

    private readonly int targetBytes;
    private readonly int minFragmentBytes;
    private readonly List<int> active = new();

    public BatchStrategy(int targetBytes = MaxBatchBytes, int minFragmentBytes = MinFragmentBytes)
    {
        this.targetBytes = Math.Max(1, targetBytes);
        this.minFragmentBytes = Math.Max(1, Math.Min(minFragmentBytes, this.targetBytes));
    }

    public int TargetBytes => targetBytes;

    public int GetFlushThreshold(int pendingBytes) => targetBytes;

    public void Begin(IReadOnlyList<int> ready, IOrderedQueues queues)
    {
        active.Clear();
        for (var i = 0; i < ready.Count; i++)
        {
            var outbox = ready[i];
            if (queues.HasRuns(outbox))
                active.Add(outbox);
        }
    }

    public bool Plan(IOrderedQueues queues, List<OutboxGrant> grants)
    {
        grants.Clear();
        PruneEmpty(queues);
        if (active.Count == 0)
            return false;

        var share = Math.Max(1, targetBytes / active.Count);
        var fragmentSize = Math.Max(share, minFragmentBytes);
        for (var i = 0; i < active.Count; i++)
        {
            grants.Add(OutboxGrant.Budget(active[i], share, fragmentSize, minFragmentBytes));
        }
        return true;
    }

    public void Exclude(int outbox)
    {
        var index = active.IndexOf(outbox);
        if (index >= 0)
            active.RemoveAt(index);
    }

    public void Commit(IOrderedQueues queues) => PruneEmpty(queues);

    public void Reset() => active.Clear();

    private void PruneEmpty(IOrderedQueues queues)
    {
        for (var i = active.Count - 1; i >= 0; i--)
        {
            if (!queues.HasRuns(active[i]))
                active.RemoveAt(i);
        }
    }
}
