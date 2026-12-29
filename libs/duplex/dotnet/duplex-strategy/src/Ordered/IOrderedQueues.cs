#nullable enable
namespace Typeport.Duplex.Strategy;

/// <summary>
/// Read-only metadata view over the transport's ordered outboxes for an ordered delivery strategy.
/// Exposes queue counts and byte backlog without exposing wire bytes, frame offsets, or route layout.
/// </summary>
public interface IOrderedQueues
{
    int Count { get; }

    bool HasRuns(int outbox);

    int GetPendingBytes(int outbox);

    bool IsFragmenting(int outbox);
}
