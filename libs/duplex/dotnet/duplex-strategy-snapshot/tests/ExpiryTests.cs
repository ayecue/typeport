namespace Typeport.Duplex.Strategy.Tests;

public class ExpiryTests
{
    [Fact]
    public void should_update_expiry_and_eligibility_during_a_partial_flush()
    {
        var fixture = new SnapshotFixture(SnapshotFixture.Timed);
        var first = fixture.Submit(1, 10, 0);
        fixture.Submit(2, 10, 1);
        var third = fixture.Submit(3, 10, 2);
        fixture.Flush();
        fixture.Snapshots.Select(handle =>
            handle == first.Handle ? Selection.Accepted : Selection.Full
        );
        Assert.Equal(101, fixture.Snapshots.Deadline);

        var replacement = fixture.Submit(2, 20, 3);
        fixture.Snapshots.Select(handle =>
            handle == third.Handle ? Selection.Accepted : Selection.Blocked
        );
        Assert.Equal(103, fixture.Snapshots.Deadline);
        Assert.Equal(20, fixture.Snapshots.GetStats().PendingBytes);

        var next = fixture.Submit(4, 10, 4);
        Assert.Equal([replacement.Handle!], fixture.SelectAll());
        Assert.False(fixture.Snapshots.IsReady);
        Assert.Equal(44, fixture.Snapshots.Deadline);
        Assert.Empty(fixture.Advance(44));
        Assert.Equal(104, fixture.Snapshots.Deadline);
        Assert.Equal([next.Handle!], fixture.SelectAll());
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);
    }

    [Fact]
    public void should_clear_the_interval_after_the_last_flushed_key_is_selected()
    {
        var fixture = new SnapshotFixture(SnapshotFixture.Timed);
        var first = fixture.Submit(1, 10, 0);
        var second = fixture.Submit(2, 10, 0);
        fixture.Flush();
        var pending = fixture.Submit(3, 10, 1);
        Assert.Same(pending.Handle, fixture.Snapshots.Invalidate(fixture.Binding, 3));
        fixture.Snapshots.Select(handle =>
            handle == first.Handle ? Selection.Accepted : Selection.Full
        );
        Assert.Equal(41, fixture.Snapshots.Deadline);
        Assert.Equal([second.Handle!], fixture.SelectAll());
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);
    }

    [Fact]
    public void should_store_a_key_at_a_new_position_when_it_expires_exactly_now()
    {
        var fixture = new SnapshotFixture();
        var expired = fixture.Submit(1, 10, 0);
        var pending = fixture.Submit(2, 10, 1);
        fixture.Flush();

        Assert.Empty(fixture.Advance(99));
        Assert.Equal([expired.Handle!], fixture.Advance(100));
        var stored = fixture.Submit(1, 20, 100);

        Assert.Null(stored.Previous);
        Assert.Equal((2, 30, 0, 1, 0, 0), fixture.Count());
        Assert.Equal([pending.Handle!], fixture.SelectAll());
        fixture.Flush();
        Assert.Equal([stored.Handle!], fixture.SelectAll());
    }

    [Fact]
    public void should_report_the_earliest_deadline_of_the_bindings()
    {
        var fixture = new SnapshotFixture();
        var timedBinding = fixture.AddBinding(SnapshotFixture.Timed);
        var manual = fixture.Submit(1, 10, 0);
        fixture.Submit(1, 10, 10, timedBinding);
        var timed = fixture.Submit(1, 10, 20, timedBinding);

        Assert.Equal(50, fixture.Snapshots.Deadline);
        Assert.Empty(fixture.Advance(49));
        Assert.False(fixture.Snapshots.IsReady);

        Assert.Empty(fixture.Advance(50));
        Assert.True(fixture.Snapshots.IsReady);
        Assert.Equal(100, fixture.Snapshots.Deadline);

        Assert.Equal([manual.Handle!], fixture.Advance(100));
        Assert.Equal(120, fixture.Snapshots.Deadline);
        Assert.Equal([timed.Handle!], fixture.SelectAll());
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);
    }

    [Fact]
    public void should_restart_the_interval_once_a_binding_is_empty()
    {
        var fixture = new SnapshotFixture(SnapshotFixture.Timed);
        fixture.Submit(1, 10, 0);
        fixture.Snapshots.Invalidate(fixture.Binding, 1);
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);

        fixture.Submit(1, 10, 30);

        Assert.Equal(70, fixture.Snapshots.Deadline);
    }
}
