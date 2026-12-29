#nullable enable
using System.Collections.Generic;

namespace Typeport.Duplex.Strategy;

/// <summary>
/// Pure scheduling and budget-allocation policy for ordered transport output.
/// </summary>
public interface IOrderedStrategy
{
    int TargetBytes { get; }

    int GetFlushThreshold(int pendingBytes);

    void Begin(IReadOnlyList<int> ready, IOrderedQueues queues);

    bool Plan(IOrderedQueues queues, List<OutboxGrant> grants);

    void Exclude(int outbox);

    void Commit(IOrderedQueues queues);

    void Reset();
}
