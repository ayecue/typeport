namespace Typeport.Duplex.Strategy.Tests;

public class ExpiryTests
{
    [Fact]
    public void should_store_a_key_at_a_new_position_when_it_expires_exactly_now()
    {
        var fixture = new SnapshotFixture();
        var expired = fixture.Offer(1, 10, 0);
        var pending = fixture.Offer(2, 10, 1);
        fixture.Flush();

        Assert.Empty(fixture.Advance(99));
        Assert.Equal([expired.Handle!], fixture.Advance(100));
        var stored = fixture.Offer(1, 20, 100);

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
        var manual = fixture.Offer(1, 10, 0);
        fixture.Offer(1, 10, 10, timedBinding);
        var timed = fixture.Offer(1, 10, 20, timedBinding);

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
        fixture.Offer(1, 10, 0);
        fixture.Snapshots.Invalidate(fixture.Binding, 1);
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);

        fixture.Offer(1, 10, 30);

        Assert.Equal(70, fixture.Snapshots.Deadline);
    }
}
