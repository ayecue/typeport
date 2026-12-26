using System.Collections.Concurrent;
using Typeport.Duplex.Diagnostics.Events;

namespace Typeport.Duplex.Example.Export.Tests.Support;

/// <summary>Copies what the tests check, because the worker reuses the batch.</summary>
internal sealed class RecordingSink : IExportSink
{
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

    private readonly BlockingCollection<Copy> records = new();
    private readonly SemaphoreSlim start = new(0);
    private readonly SemaphoreSlim release = new(0);

    public bool IsBlocked { get; set; }

    public Exception? Failure { get; set; }

    public Thread? Thread { get; private set; }

    public int WaitingCount => records.Count;

    public void Export(ExportBatch batch)
    {
        Thread = Thread.CurrentThread;
        start.Release();
        if (IsBlocked)
            release.Wait();
        if (Failure != null)
            throw Failure;
        var transports = batch.Transports.ToArray();
        records.Add(
            new Copy(
                batch.Sequence,
                batch.SkippedTicks,
                transports,
                transports.SelectMany(sample => batch.GetEvents(sample).ToArray()).ToArray(),
                batch.Channels.ToArray()
            )
        );
    }

    public void WaitForStart() => Assert.True(start.Wait(WaitLimit));

    public void Release()
    {
        IsBlocked = false;
        release.Release();
    }

    public Copy TakeNext() =>
        records.TryTake(out var record, WaitLimit)
            ? record
            : throw new TimeoutException("no batch arrived");

    public static void WaitForCompletion(ExportSlot slot) =>
        Assert.True(SpinWait.SpinUntil(() => !slot.IsSubmitted, WaitLimit));

    internal sealed record Copy(
        long Sequence,
        long SkippedTicks,
        TransportSample[] Transports,
        LogEvent[] Events,
        ChannelSample[] Channels
    );
}
