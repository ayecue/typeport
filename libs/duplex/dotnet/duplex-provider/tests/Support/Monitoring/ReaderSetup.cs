using System.Runtime.CompilerServices;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal static class ReaderSetup
{
    // Separate, so that no local variable of the test can retain the provider.
    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static ReaderSet CreateReaders()
    {
        var provider = new MonitoredProvider(MonitorSetup.Options);
        provider.Open();
        Assert.True(provider.Transport.TryGetMetrics(out var metrics));
        Assert.True(provider.Channel.TryGetMetrics(out var channel));
        return new ReaderSet(
            new WeakReference(provider.Transport),
            new WeakReference(provider.Router),
            metrics,
            channel,
            provider.Log!
        );
    }

    internal static void Collect()
    {
        for (var pass = 0; pass < 3; pass++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }
    }

    internal static Exception? RecordOnThread(Action action)
    {
        Exception? error = null;
        var thread = new Thread(() => error = Record.Exception(action));
        thread.Start();
        Assert.True(thread.Join(TimeSpan.FromSeconds(10)));
        return error;
    }

    internal sealed record ReaderSet(
        WeakReference Target,
        WeakReference Router,
        TransportMetricsReader Transport,
        ChannelMetricsReader Channel,
        LogReader Log
    );
}
