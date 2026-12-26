using System.Runtime.CompilerServices;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Support.Monitoring;

internal static class StopSetup
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static WeakReference CreateEndedDriver(Hub hub, bool isStopped)
    {
        var driver = CreateDriver(hub, new SuppliedStream([]));
        driver.Start();
        if (isStopped)
            Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);
        else
        {
            driver.Dispose();
            hub.RunReadyWork();
        }
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
        return new WeakReference(driver.Driver);
    }

    internal static StreamConnection CreateDriver(Hub hub, System.IO.Stream stream) =>
        new(hub, stream, options: MonitorSetup.Options);

    internal static void RunElsewhere(Action action)
    {
        var thread = new Thread(() => action());
        thread.Start();
        Assert.True(thread.Join(WaitLimit));
    }

    internal static TransportMetrics ReadMetrics(StreamConnection driver)
    {
        Assert.True(driver.Transport.TryGetMetrics(out var metrics));
        return metrics.Read();
    }

    internal static void AssertEnd(StreamConnection driver, FailureCategory? failure)
    {
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
        var final = ReadMetrics(driver);
        Assert.Equal(TransportPhase.Ended, final.Phase);
        Assert.Equal(ErrorCode.ConnectionLoss, final.EndReason);
        Assert.Equal(failure, final.Failure);
        Assert.NotNull(final.Gauges);
        Assert.True(driver.Transport.TryTakeLogReader(out var log));
        Assert.Equal(ErrorCode.ConnectionLoss, log.EndReason);
    }
}
