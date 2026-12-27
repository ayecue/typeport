using Typeport.Duplex.Diagnostics.Network.Tests.Support;

namespace Typeport.Duplex.Diagnostics.Network.Tests;

public class RecorderTests
{
    [Fact]
    public void should_distinguish_submitted_and_completed_records()
    {
        var setup = new RecorderSetup(tracksCompletion: true, reportsFailures: true);
        setup.Observer.RecordSubmitted(5);
        setup.Observer.RecordCompleted();
        setup.Observer.RecordSubmitted(7);
        setup.Source.IsSubmissionPending = true;

        var sample = setup.Reader.Read();

        Assert.Equal(2, sample.Counters.RecordsSubmitted);
        Assert.Equal(12, sample.Counters.BytesSubmitted);
        Assert.Equal(1, sample.Counters.RecordsCompleted);
        Assert.True(sample.Gauges!.Value.IsSubmissionPending);
    }

    [Fact]
    public void should_omit_what_the_driver_does_not_report()
    {
        var setup = new RecorderSetup(tracksCompletion: false, reportsFailures: false);
        setup.Observer.RecordSubmitted(5);

        var sample = setup.Reader.Read();

        Assert.Null(sample.Counters.RecordsCompleted);
        Assert.Null(sample.Counters.SubmissionFailures);
        Assert.Null(sample.Gauges!.Value.IsSubmissionPending);
        Assert.Null(sample.Gauges.Value.LastDriverBytes);
    }

    [Theory]
    [InlineData(FailureCategory.Write, true, 1)]
    [InlineData(FailureCategory.Write, false, 0)]
    [InlineData(FailureCategory.Write, null, 1)]
    [InlineData(FailureCategory.Flush, true, 0)]
    public void should_count_only_the_failure_of_a_submitted_record(
        FailureCategory failure,
        bool? isPending,
        long expected
    )
    {
        var setup = new RecorderSetup(isPending != null, reportsFailures: true);
        setup.Source.IsSubmissionPending = isPending;

        setup.BeginEnd(failure);

        Assert.Equal(expected, setup.Reader.Read().Counters.SubmissionFailures);
    }

    [Fact]
    public void should_include_the_facts_of_the_cleanup_and_keep_its_first_gauges()
    {
        var setup = new RecorderSetup(tracksCompletion: true, reportsFailures: true);
        setup.Observer.RecordDriverBytes(9);
        setup.Source.IsSubmissionPending = true;
        setup.BeginEnd(null);
        setup.Source.IsSubmissionPending = false;
        setup.Observer.RecordCompleted();
        Assert.Equal(TransportPhase.EndTransition, setup.Reader.Read().Phase);

        setup.Observer.FinishEnd();

        var final = setup.Reader.Read();
        Assert.Equal(TransportPhase.End, final.Phase);
        Assert.Equal(1, final.Counters.RecordsCompleted);
        Assert.True(final.Gauges!.Value.IsSubmissionPending);
        Assert.Equal(9, final.Gauges.Value.LastDriverBytes);
        setup.Observer.RecordReceived(1);
        Assert.Equal(final, setup.Reader.Read());
    }

    [Fact]
    public void should_stop_a_total_at_its_maximum()
    {
        var setup = new RecorderSetup(tracksCompletion: true, reportsFailures: true);
        setup.Observer.RecordReceived(long.MaxValue - 1);
        Assert.False(setup.Reader.Read().Counters.IsSaturated);

        setup.Observer.RecordReceived(2);

        var counters = setup.Reader.Read().Counters;
        Assert.Equal(long.MaxValue, counters.BytesReceived);
        Assert.Equal(2, counters.RecordsReceived);
        Assert.True(counters.IsSaturated);
    }
}
