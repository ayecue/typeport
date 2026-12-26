using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Support.Monitoring;

internal static class FailureSetup
{
    internal static StreamConnection CreateDriver(
        Hub hub,
        System.IO.Stream stream,
        byte[]? output = null
    ) => new(hub, stream, new RecordingSecurity { Handshake = output }, MonitorSetup.Options);

    internal static void AssertEnd(
        Hub hub,
        StreamConnection driver,
        FailureCategory? failure,
        long submissionFailures
    )
    {
        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    hub.RunReadyWork();
                    return driver.Transport.EndReason != null;
                },
                WaitLimit
            )
        );
        Assert.True(driver.Transport.TryGetMetrics(out var metrics));
        var final = metrics.Read();
        Assert.Equal(TransportPhase.Ended, final.Phase);
        Assert.Equal(ErrorCode.ConnectionLoss, final.EndReason);
        Assert.Equal(failure, final.Failure);
        Assert.Equal(submissionFailures, final.Counters.SubmissionFailures);
        Assert.True(driver.Transport.TryTakeLogReader(out var log));
        var entries = new LogEvent[2];
        Assert.Equal(1, log.Read(entries));
        Assert.Equal(failure, entries[0].Failure);
        Assert.Equal(
            failure == null ? LogSeverity.Information : LogSeverity.Warning,
            entries[0].Severity
        );
    }
}
