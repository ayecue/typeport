using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.MetricSetup;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class TransportMetricsTests
{
    [Fact]
    public void should_count_records_with_their_sealed_length()
    {
        var provider = new MonitoredProvider(
            MonitoredProvider.Metrics,
            security: new RecordSecurity(initiate: true)
        );
        var handshake = new byte[] { 9, 9 };
        provider.Receive(handshake);
        var open = FixtureSetup.CreateOpenBatch();

        provider.Receive(open);

        var counters = provider.ReadTransport().Counters;
        Assert.Equal(2, counters.RecordsReceived);
        Assert.Equal(handshake.Length + open.Length, counters.BytesReceived);
        Assert.Equal(provider.Driver.SentBatches.Count, counters.RecordsSubmitted);
        Assert.Equal(
            provider.Driver.SentBatches.Sum(batch => batch.Length),
            counters.BytesSubmitted
        );
        Assert.True(counters.RecordsSubmitted > 1);
    }

    [Fact]
    public void should_count_a_submission_before_a_synchronous_reply()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        var previousCount = provider.ReadTransport().Counters.RecordsSubmitted;
        long? nestedCount = null;
        provider.Driver.OnSend = () =>
            nestedCount = provider.ReadTransport().Counters.RecordsSubmitted;

        provider.Channel.Send(FixtureSetup.CreateProgress(new("update")));
        provider.Hub.RunReadyWork();

        Assert.Equal(previousCount + 1, nestedCount);
    }

    [Fact]
    public void should_count_an_unrouted_slice_and_the_invalid_rest_once()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        var logCount = 0;
        provider.Router.OnLog = () => logCount++;
        provider.Open();

        provider.Receive(InvalidBatches.EncodeTruncatedBatch());

        var counters = provider.ReadTransport().Counters;
        Assert.Equal(1, logCount);
        Assert.Equal(1, counters.UnroutedSlices);
        Assert.Equal(1, counters.InvalidBatches);
        Assert.Equal(0, counters.MalformedSlices);
        Assert.Equal(0, provider.ReadChannel().Counters.InvalidNotifications);
    }

    [Fact]
    public void should_count_an_invalid_batch_header()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);

        provider.Receive([]);

        Assert.Equal(1, provider.ReadTransport().Counters.InvalidBatches);
    }

    [Fact]
    public void should_separate_a_malformed_frame_from_an_invalid_message()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();

        provider.Receive(InvalidBatches.EncodeMalformedFrame());
        provider.Receive(InvalidBatches.EncodeMalformedLog());

        Assert.Equal(1, provider.ReadTransport().Counters.MalformedSlices);
        Assert.Equal(1, provider.ReadChannel().Counters.InvalidNotifications);
    }

    [Fact]
    public void should_not_count_a_failed_handler_as_invalid_input()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        provider.Router.OnLog = () => throw new ArgumentException("handler");

        Assert.Throws<ArgumentException>(() => provider.Receive(EncodeLog()));

        Assert.Equal(0, provider.ReadTransport().Counters.MalformedSlices);
        Assert.Equal(0, provider.ReadChannel().Counters.InvalidNotifications);
    }

    [Fact]
    public void should_count_one_blocked_period_across_retries_and_writers()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Driver.QueuedBytes = FullQueue;
        provider.Transport.Receive(FixtureSetup.CreateOpenBatch());
        for (var retry = 0; retry < 5; retry++)
            provider.Advance(FallbackMilliseconds);

        var blocked = provider.ReadTransport();
        Assert.Equal(1, blocked.Counters.CapacityRequests);
        Assert.True(blocked.Gauges!.Value.IsWaitingForCapacity);
        Assert.Equal(FullQueue, blocked.Gauges.Value.LastDriverBytes);
        Assert.Equal(
            HandshakeState.Processing,
            provider.ReadChannel().Gauges!.Value.HandshakeState
        );

        provider.Driver.QueuedBytes = 0;
        provider.Advance(FallbackMilliseconds);

        var resumed = provider.ReadTransport();
        Assert.Equal(1, resumed.Counters.CapacityRequests);
        Assert.False(resumed.Gauges!.Value.IsWaitingForCapacity);
        Assert.Equal(HandshakeState.Success, provider.ReadChannel().Gauges!.Value.HandshakeState);

        provider.Driver.QueuedBytes = FullQueue;
        provider.Channel.Close();
        Assert.Equal(2, provider.ReadTransport().Counters.CapacityRequests);
    }

    [Fact]
    public void should_not_query_the_driver_for_a_sample()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        var isQueried = false;
        provider.Driver.OnCapacity = () => isQueried = true;

        provider.ReadTransport();
        provider.ReadChannel();

        Assert.False(isQueried);
    }

    [Fact]
    public void should_omit_the_driver_bytes_without_a_queuing_driver()
    {
        var provider = new MonitoredProvider(
            MonitoredProvider.Metrics,
            driver: new ReportingDriver()
        );
        provider.Open();

        Assert.Null(provider.ReadTransport().Gauges!.Value.LastDriverBytes);
    }

    [Fact]
    public void should_count_one_read_pause_until_the_messages_have_run()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        _ = new TestSupport.Sensor.Provider.StationChannel(
            provider.Transport,
            new FragmentSetup.SilenceRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        provider.Hub.RunReadyWork();
        FragmentSetup.Open(provider.Transport, TestSupport.Sensor.Provider.Sensor.Definition);
        provider.Hub.RunReadyWork();

        provider.Hub.Post(() =>
        {
            provider.Transport.Receive(SensorSetup.EncodeSilences(5000));
            var paused = provider.ReadTransport().Gauges!.Value;
            Assert.True(paused.AreReadsPaused);
            Assert.True(paused.ReadyMessages > 0);
            Assert.Equal(2, paused.AttachedChannels);
        });
        provider.Hub.RunReadyWork();

        var metrics = provider.ReadTransport();
        Assert.Equal(1, metrics.Counters.ReadPauses);
        Assert.False(metrics.Gauges!.Value.AreReadsPaused);
        Assert.Equal(0, metrics.Gauges.Value.ReadyMessages);
    }
}
