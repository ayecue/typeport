namespace Typeport.Duplex.Strategy.Tests;

internal sealed class SnapshotFixture
{
    public static readonly SnapshotLimits Limits = new(3, 100, 50);
    public static readonly SnapshotOptions Manual = new(Limits, 100);
    public static readonly SnapshotOptions Timed = new(Limits, 100, 40);

    public SnapshotFixture(SnapshotOptions? options = null, DeliveryPolicy? policy = null)
    {
        Snapshots = policy == null ? new(Limits) : new(Limits, policy);
        Binding = AddBinding(options ?? Manual);
    }

    public SnapshotStrategy Snapshots { get; }
    public object Binding { get; }

    public object AddBinding(SnapshotOptions options)
    {
        var binding = new object();
        Snapshots.Bind(binding, options);
        return binding;
    }

    public TestSubmission Submit(uint key, int bytes, long now, object? binding = null)
    {
        var submission = new TestSubmission(binding ?? Binding, key, bytes, now);
        Snapshots.Submit(submission);
        submission.Commit();
        return submission;
    }

    public List<object> Advance(long now)
    {
        var discarded = new List<object>();
        Snapshots.Advance(now, discarded.Add);
        return discarded;
    }

    public void Flush() => Snapshots.Flush(Binding);

    public void ProcessSnapshots(bool expire, Action<object> callback)
    {
        if (expire)
            Snapshots.Advance(100, callback);
        else
            Snapshots.Select(handle =>
            {
                callback(handle);
                return Selection.Accepted;
            });
    }

    public List<object> SelectAll()
    {
        var selected = new List<object>();
        Snapshots.Select(handle =>
        {
            selected.Add(handle);
            return Selection.Accepted;
        });
        return selected;
    }

    public (
        int Keys,
        int Bytes,
        long Replaced,
        long Expired,
        long Invalidated,
        long Committed
    ) Count()
    {
        var stats = Snapshots.GetStats();
        return (
            stats.PendingKeys,
            stats.PendingBytes,
            stats.Replaced,
            stats.Expired,
            stats.Invalidated,
            stats.Committed
        );
    }
}
