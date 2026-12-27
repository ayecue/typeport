namespace Typeport.Duplex.Strategy.Tests;

public class SubmissionTests
{
    [Fact]
    public void should_publish_a_timed_snapshot_only_on_commit()
    {
        var fixture = new SnapshotFixture(SnapshotFixture.Timed);
        var submission = new TestSubmission(fixture.Binding, 1, 25, 5);
        fixture.Snapshots.Submit(submission);
        Assert.Equal((0, 0, 0, 0, 0, 0), fixture.Count());
        Assert.Equal(long.MaxValue, fixture.Snapshots.Deadline);
        Assert.False(fixture.Snapshots.IsReady);

        submission.Commit();
        Assert.Equal((1, 25, 0, 0, 0, 0), fixture.Count());
        Assert.Equal(45, fixture.Snapshots.Deadline);
        fixture.Advance(45);
        Assert.Equal([submission.Handle!], fixture.SelectAll());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_a_key_changed_during_admission(bool replace)
    {
        var fixture = new SnapshotFixture();
        if (replace)
            fixture.Submit(1, 10, 0);
        var stale = new TestSubmission(fixture.Binding, 1, 15, 1);
        fixture.Snapshots.Submit(stale);
        var current = fixture.Submit(1, 20, 2);

        Assert.Throws<UnavailableException>(stale.Commit);
        Assert.Equal((1, 20, replace ? 1 : 0, 0, 0, 0), fixture.Count());
        fixture.Flush();
        Assert.Equal([current.Handle!], fixture.SelectAll());
    }

    [Fact]
    public void should_recheck_the_shared_limit_before_publishing_a_handle()
    {
        var fixture = new SnapshotFixture();
        var other = fixture.AddBinding(SnapshotFixture.Manual);
        var stale = new TestSubmission(fixture.Binding, 1, 50, 0);
        fixture.Snapshots.Submit(stale);
        var first = fixture.Submit(1, 30, 0, other);
        var second = fixture.Submit(2, 30, 0, other);

        Assert.Throws<RejectedException>(stale.Commit);
        Assert.Equal((2, 60, 0, 0, 0, 0), fixture.Count());
        fixture.Snapshots.Flush(other);
        Assert.Equal([first.Handle!, second.Handle!], fixture.SelectAll());
    }

    [Fact]
    public void should_replace_a_pending_value_in_its_position()
    {
        var fixture = new SnapshotFixture();
        var first = fixture.Submit(1, 10, 0);
        var second = fixture.Submit(2, 10, 0);

        var replacement = fixture.Submit(1, 20, 5);

        Assert.Same(first.Handle, replacement.Previous);
        Assert.Equal((2, 30, 1, 0, 0, 0), fixture.Count());
        fixture.Flush();
        Assert.Equal([replacement.Handle!, second.Handle!], fixture.SelectAll());
        Assert.Equal((0, 0, 1, 0, 0, 2), fixture.Count());
    }

    [Fact]
    public void should_keep_a_replaced_value_eligible()
    {
        var fixture = new SnapshotFixture();
        fixture.Submit(1, 10, 0);
        fixture.Flush();

        var replacement = fixture.Submit(1, 10, 1);
        fixture.Submit(2, 10, 1);

        Assert.True(fixture.Snapshots.IsReady);
        Assert.Equal([replacement.Handle!], fixture.SelectAll());
        Assert.False(fixture.Snapshots.IsReady);
    }

    [Fact]
    public void should_keep_the_pending_value_when_a_submission_is_refused()
    {
        var fixture = new SnapshotFixture();
        object[] pending =
        [
            fixture.Submit(1, 40, 0).Handle!,
            fixture.Submit(2, 30, 0).Handle!,
            fixture.Submit(3, 30, 0).Handle!,
        ];
        var failing = new TestSubmission(fixture.Binding, 1, 40, 1)
        {
            Failure = new RejectedException(),
        };

        Assert.Throws<RejectedException>(() => fixture.Submit(4, 1, 1));
        Assert.Throws<RejectedException>(() => fixture.Submit(1, 41, 1));
        Assert.Throws<RejectedException>(() => fixture.Submit(1, 51, 1));
        Assert.Throws<RejectedException>(() => fixture.Snapshots.Submit(failing));

        Assert.Equal((3, 100, 0, 0, 0, 0), fixture.Count());
        Assert.Equal(100, fixture.Snapshots.Deadline);
        fixture.Flush();
        Assert.Equal(pending, fixture.SelectAll());
    }

    [Theory]
    [InlineData(0, 2)]
    [InlineData(long.MaxValue, 1)]
    [InlineData(long.MaxValue, 102)]
    public void should_reject_an_insertion_outside_the_binding_options(long deadline, long expires)
    {
        var fixture = new SnapshotFixture(policy: _ => Proposal.Insert(deadline, expires));

        Assert.Throws<UnavailableException>(() => fixture.Submit(1, 10, 1));
        Assert.Equal((0, 0, 0, 0, 0, 0), fixture.Count());
    }

    [Fact]
    public void should_reject_a_replacement_of_nothing()
    {
        var fixture = new SnapshotFixture(policy: _ => Proposal.Replace(new object(), 50));

        Assert.Throws<UnavailableException>(() => fixture.Submit(1, 10, 1));
    }

    [Fact]
    public void should_reject_the_submission_when_the_policy_refuses_it()
    {
        var fixture = new SnapshotFixture(policy: _ => Proposal.Refuse());

        Assert.Throws<RejectedException>(() => fixture.Submit(1, 10, 1));
    }

    [Fact]
    public void should_reject_a_proposal_once_its_policy_releases_the_binding()
    {
        SnapshotFixture? fixture = null;
        fixture = new SnapshotFixture(policy: update =>
        {
            fixture!.Snapshots.Release(fixture.Binding);
            return Snapshot.Propose(update);
        });

        Assert.Throws<UnavailableException>(() => fixture.Submit(1, 10, 1));
        Assert.Equal((0, 0, 0, 0, 0, 0), fixture.Count());
    }

    [Fact]
    public void should_reject_a_replacement_once_its_policy_invalidates_the_key()
    {
        SnapshotFixture? fixture = null;
        fixture = new SnapshotFixture(policy: update =>
        {
            if (update.Previous != null)
                fixture!.Snapshots.Invalidate(fixture.Binding, update.Key);
            return Snapshot.Propose(update);
        });
        fixture.Submit(1, 10, 0);

        Assert.Throws<UnavailableException>(() => fixture.Submit(1, 10, 1));
        Assert.Equal((0, 0, 0, 0, 1, 0), fixture.Count());
    }
}
