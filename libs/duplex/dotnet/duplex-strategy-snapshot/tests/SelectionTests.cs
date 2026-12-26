namespace Typeport.Duplex.Strategy.Tests;

public class SelectionTests
{
    [Fact]
    public void should_keep_blocked_values_and_stop_at_a_full_batch()
    {
        var fixture = new SnapshotFixture();
        var blocked = fixture.Offer(1, 10, 0).Handle!;
        var accepted = fixture.Offer(2, 10, 0).Handle!;
        var refused = fixture.Offer(3, 10, 0).Handle!;
        var results = new Queue<Selection>([Selection.Blocked, Selection.Accepted, Selection.Full]);
        var offered = new List<object>();
        fixture.Flush();

        fixture.Snapshots.Select(handle =>
        {
            offered.Add(handle);
            return results.Dequeue();
        });

        Assert.Equal([blocked, accepted, refused], offered);
        Assert.True(fixture.Snapshots.IsReady);
        Assert.Equal([blocked, refused], fixture.SelectAll());
        Assert.Equal((0, 0, 0, 0, 0, 3), fixture.Count());
    }

    [Fact]
    public void should_select_values_of_a_flushed_binding_alone()
    {
        var fixture = new SnapshotFixture();
        fixture.Offer(1, 10, 0, fixture.AddBinding(SnapshotFixture.Manual));
        var flushed = fixture.Offer(1, 10, 0);

        fixture.Flush();

        Assert.Equal([flushed.Handle!], fixture.SelectAll());
        Assert.Equal((1, 10, 0, 0, 0, 1), fixture.Count());
    }

    [Fact]
    public void should_remove_the_values_of_a_released_binding()
    {
        var fixture = new SnapshotFixture();
        fixture.Offer(1, 10, 0);
        fixture.Offer(2, 20, 0);
        fixture.Offer(1, 30, 0, fixture.AddBinding(SnapshotFixture.Manual));
        fixture.Flush();

        fixture.Snapshots.Release(fixture.Binding);

        Assert.False(fixture.Snapshots.IsReady);
        Assert.Equal((1, 30, 0, 0, 2, 0), fixture.Count());
    }

    [Fact]
    public void should_invalidate_the_current_value_of_a_key_once()
    {
        var fixture = new SnapshotFixture();
        fixture.Offer(1, 10, 0);
        var current = fixture.Offer(1, 10, 1);

        Assert.Null(fixture.Snapshots.Invalidate(fixture.Binding, 2));
        Assert.Same(current.Handle, fixture.Snapshots.Invalidate(fixture.Binding, 1));
        Assert.Null(fixture.Snapshots.Invalidate(fixture.Binding, 1));
        Assert.Equal((0, 0, 1, 0, 1, 0), fixture.Count());
    }

    [Fact]
    public void should_return_stats_that_later_deliveries_leave_unchanged()
    {
        var fixture = new SnapshotFixture();
        var before = fixture.Snapshots.GetStats();

        fixture.Offer(1, 10, 0);

        Assert.Equal(0, before.PendingKeys);
    }
}
