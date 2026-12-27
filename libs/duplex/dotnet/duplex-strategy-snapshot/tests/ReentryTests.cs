namespace Typeport.Duplex.Strategy.Tests;

public class ReentryTests
{
    [Theory]
    [InlineData(Selection.Blocked)]
    [InlineData(Selection.Full)]
    public void should_preserve_replacements_when_selection_cannot_commit(Selection result)
    {
        var fixture = new SnapshotFixture();
        var first = fixture.Submit(1, 10, 0).Handle!;
        var second = fixture.Submit(2, 20, 0).Handle!;
        var third = fixture.Submit(3, 30, 0).Handle!;
        var visited = new List<object>();
        object? replacement = null;
        fixture.Flush();
        fixture.Snapshots.Select(handle =>
        {
            visited.Add(handle);
            if (handle != first)
                return Selection.Accepted;
            Assert.Same(second, fixture.Snapshots.Invalidate(fixture.Binding, 2));
            replacement = fixture.Submit(1, 40, 50).Handle;
            return result;
        });
        var full = result == Selection.Full;
        Assert.Equal<object>(full ? [first] : [first, third], visited);
        Assert.Equal(full ? (2, 70, 1, 0, 1, 0) : (1, 40, 1, 0, 1, 1), fixture.Count());
        Assert.True(fixture.Snapshots.IsReady);
        Assert.Equal(full ? 100 : 150, fixture.Snapshots.Deadline);
        Assert.Equal<object>(full ? [replacement!, third] : [replacement!], fixture.SelectAll());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_a_replacement_of_the_current_handle(bool expire)
    {
        var fixture = new SnapshotFixture();
        var first = fixture.Submit(1, 10, 0).Handle;
        object? replacement = null;
        fixture.Flush();
        fixture.ProcessSnapshots(
            expire,
            handle =>
            {
                Assert.Same(first, handle);
                replacement = fixture.Submit(1, 20, 100).Handle;
            }
        );
        Assert.Equal((1, 20, 1, 0, 0, 0), fixture.Count());
        Assert.Equal(200, fixture.Snapshots.Deadline);
        Assert.Equal([replacement!], fixture.SelectAll());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_visit_the_next_live_key_before_newly_inserted_keys(bool expire)
    {
        var fixture = new SnapshotFixture();
        var first = fixture.Submit(1, 10, 0).Handle!;
        var second = fixture.Submit(2, 20, 0).Handle!;
        var third = fixture.Submit(3, 30, 0).Handle!;
        var visited = new List<object>();
        object? next = null;
        fixture.Flush();
        fixture.ProcessSnapshots(
            expire,
            handle =>
            {
                visited.Add(handle);
                if (handle != first)
                    return;
                Assert.Same(first, fixture.Snapshots.Invalidate(fixture.Binding, 1));
                Assert.Same(second, fixture.Snapshots.Invalidate(fixture.Binding, 2));
                next = fixture.Submit(1, 40, 100).Handle;
                fixture.Flush();
            }
        );
        Assert.Equal([first, third], visited);
        Assert.Equal((1, 40, 0, expire ? 1 : 0, 2, expire ? 0 : 1), fixture.Count());
        Assert.Equal([next!], fixture.SelectAll());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_charge_a_released_binding_only_once(bool expire)
    {
        var fixture = new SnapshotFixture();
        fixture.Submit(1, 10, 0);
        fixture.Submit(2, 20, 0);
        fixture.Flush();
        fixture.ProcessSnapshots(expire, _ => fixture.Snapshots.Release(fixture.Binding));
        Assert.Equal((0, 0, 0, 0, 2, 0), fixture.Count());
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);
        Assert.False(fixture.Snapshots.IsReady);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_skip_the_current_key_during_nested_callbacks_and_recover_after_an_exception(
        bool expire
    )
    {
        var fixture = new SnapshotFixture();
        var first = fixture.Submit(1, 10, 0).Handle!;
        var second = fixture.Submit(2, 20, 0).Handle!;
        fixture.Flush();
        Assert.Throws<InvalidOperationException>(() =>
            fixture.ProcessSnapshots(
                expire,
                _ =>
                {
                    Assert.Equal([second], fixture.SelectAll());
                    throw new InvalidOperationException();
                }
            )
        );
        Assert.Equal((1, 10, 0, 0, 0, 1), fixture.Count());
        Assert.Equal([first], fixture.SelectAll());
    }
}
