using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Monitoring;

public class TransportEndTests
{
    [Fact]
    public void should_keep_the_gauges_from_before_the_cleanup()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        provider.Channel.Send(FixtureSetup.CreateProgress(new("unsent")));
        TransportPhase? nestedPhase = null;
        provider.Channel.OnClose += _ => nestedPhase = provider.ReadTransport().Phase;

        provider.Transport.Disconnect();

        var final = provider.ReadTransport();
        Assert.Equal(TransportPhase.Ending, nestedPhase);
        Assert.Equal(TransportPhase.Ended, final.Phase);
        Assert.Equal(ErrorCode.ConnectionLoss, final.EndReason);
        Assert.Null(final.Failure);
        Assert.True(final.Gauges!.Value.OrderedBytes > 0);
        Assert.Equal(1, final.Gauges.Value.AttachedChannels);
        Assert.Equal(0, provider.Transport.Writer.OrderedBytes);
    }

    [Fact]
    public void should_finish_before_the_shutdown_event()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        TransportPhase? phase = null;
        provider.Transport.OnShutdown += () => phase = provider.ReadTransport().Phase;

        provider.Transport.Disconnect();

        Assert.Equal(TransportPhase.Ended, phase);
    }

    [Fact]
    public void should_finish_after_a_failed_cleanup()
    {
        var provider = new MonitoredProvider(MonitorSetup.Options);
        provider.Open();
        provider.Channel.OnEnd += _ => throw new ApplicationException("handler");

        Assert.Throws<ApplicationException>(provider.Transport.Disconnect);

        Assert.Equal(TransportPhase.Ended, provider.ReadTransport().Phase);
        Assert.Equal(ChannelPhase.Ended, provider.ReadChannel().Phase);
        Assert.Equal(LogEventKind.TransportEnded, provider.ReadLog()[^1].Kind);
    }

    [Fact]
    public void should_ignore_input_after_the_end()
    {
        var security = new RecordSecurity();
        var provider = new MonitoredProvider(MonitoredProvider.Metrics, security: security);
        provider.Open();
        provider.Channel.OnClose += _ => provider.Transport.Receive(ProviderSetup.EncodeLog());
        var previous = provider.ReadTransport().Counters.RecordsReceived;

        provider.Transport.Disconnect();
        var final = provider.ReadTransport();
        provider.Transport.Receive(ProviderSetup.EncodeLog());

        Assert.Equal(previous, final.Counters.RecordsReceived);
        Assert.Equal(final, provider.ReadTransport());
    }

    [Fact]
    public void should_attribute_a_failed_send_to_the_write()
    {
        var driver = new ReportingDriver();
        var provider = new MonitoredProvider(MonitoredProvider.Metrics, driver: driver);
        var previous = provider.ReadTransport().Counters.RecordsSubmitted;
        driver.Failure = new IOException();

        provider.Receive(FixtureSetup.CreateOpenBatch());

        var final = provider.ReadTransport();
        Assert.Equal(ErrorCode.ConnectionLoss, final.EndReason);
        Assert.Equal(FailureCategory.Write, final.Failure);
        Assert.Equal(1, final.Counters.SubmissionFailures);
        Assert.Equal(previous + 1, final.Counters.RecordsSubmitted);
    }

    [Fact]
    public void should_omit_submission_failures_a_driver_does_not_report()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);

        provider.Transport.Disconnect();

        Assert.Null(provider.ReadTransport().Counters.SubmissionFailures);
    }

    [Fact]
    public void should_not_count_a_failed_flush_as_a_submission()
    {
        var provider = new MonitoredProvider(
            MonitoredProvider.Metrics,
            driver: new ReportingDriver()
        );

        provider.Transport.Disconnect(FailureCategory.Flush);
        provider.Transport.Disconnect(FailureCategory.Write);

        var final = provider.ReadTransport();
        Assert.Equal(FailureCategory.Flush, final.Failure);
        Assert.Equal(0, final.Counters.SubmissionFailures);
    }

    [Fact]
    public void should_attribute_failed_authentication_to_the_security()
    {
        var provider = new MonitoredProvider(
            new TransportOptions(TransportMetricsCollector.Instance, new EventLogCollector()),
            security: new SecurityRefusal()
        );

        provider.Transport.Receive([1, 2, 3]);

        var final = provider.ReadTransport();
        Assert.Equal(ErrorCode.Insecure, final.EndReason);
        Assert.Equal(FailureCategory.Security, final.Failure);
        Assert.Equal(1, final.Counters.RecordsReceived);
        Assert.Equal(0, final.Counters.InvalidBatches);
        var entry = Assert.Single(provider.ReadLog());
        Assert.Equal(LogEventKind.TransportEnded, entry.Kind);
        Assert.Equal(FailureCategory.Security, entry.Failure);
    }
}
