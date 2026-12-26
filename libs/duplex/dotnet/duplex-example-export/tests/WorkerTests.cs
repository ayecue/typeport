using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Example.Export.Tests.Support;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests;

public class WorkerTests : WorkerSetup
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_finish_a_reservation_before_stopping(bool fails)
    {
        var worker = new ExportWorker(sink);
        var slot = worker.TryRegister()!;
        using var reserved = new ManualResetEventSlim();
        using var resume = new ManualResetEventSlim();
        var cancellation = TestContext.Current.CancellationToken;
        Exception? error = null;
        var owner = new Thread(() =>
        {
            error = Record.Exception(() =>
            {
                // Pause after the reservation, before the first reader.
                var sampling = false;
                var hub = new Hub(() =>
                {
                    if (!sampling)
                        return 0;
                    reserved.Set();
                    if (!resume.Wait(WaitLimit, cancellation))
                        throw new TimeoutException();
                    return fails ? throw new ApplicationException("clock") : 1;
                });
                var sampler = new ExportSampler(hub, slot);
                var transport = new PeerDriver(hub).CreateTransport(MonitoredHub.Options);
                Assert.NotNull(sampler.TryRegister(transport));
                transport.Disconnect();
                sampling = true;
                sampler.Sample();
                Assert.Equal(fails ? 1 : 0, sampler.SkippedTicks);
                Assert.Equal(!fails, sampler.IsDrained);
                var report = sampler.Stop();
                Assert.Equal(fails ? 1 : 0, report.UnreadEvents);
            });
        });
        owner.Start();
        try
        {
            Assert.True(reserved.Wait(WaitLimit, TestContext.Current.CancellationToken));
            worker.Stop();
            Assert.False(worker.WaitForEnd(TimeSpan.FromMilliseconds(100)));
            Assert.Equal(WorkerStatus.Stopping, worker.Status);
            Assert.False(slot.IsSubmitted);
        }
        finally
        {
            resume.Set();
            worker.Stop();
        }
        Assert.True(owner.Join(WaitLimit));
        Assert.Null(error);
        Assert.True(worker.WaitForEnd(WaitLimit));
        Assert.Equal(WorkerStatus.Stopped, worker.Status);
        Assert.False(slot.IsSubmitted);
        Assert.Equal(fails ? 0 : 1, sink.WaitingCount);
        if (!fails)
            Assert.Equal(LogEventKind.TransportEnded, Assert.Single(sink.TakeNext().Events).Kind);
    }

    [Fact]
    public void should_not_take_a_log_after_the_worker_stops()
    {
        var worker = new ExportWorker(sink);
        var sampler = new ExportSampler(target.Hub, worker.TryRegister()!);
        var transport = target.CreateTransport();
        Assert.True(target.Connect(transport).TryGetMetrics(out var channel));
        worker.Stop();

        Assert.Null(sampler.TryRegister(transport));
        Assert.Null(sampler.TryRegister(channel));
        Assert.True(transport.TryTakeLogReader(out _));
        Assert.True(worker.WaitForEnd(WaitLimit));
    }

    [Fact]
    public void should_export_on_a_background_thread_of_low_priority()
    {
        var worker = new ExportWorker(sink);
        var sampler = new ExportSampler(target.Hub, worker.TryRegister()!);

        sampler.Sample();
        sink.TakeNext();

        Assert.NotSame(Thread.CurrentThread, sink.Thread);
        Assert.True(sink.Thread!.IsBackground);
        Assert.Equal(ThreadPriority.BelowNormal, sink.Thread.Priority);
        worker.Stop();
        Assert.True(worker.WaitForEnd(WaitLimit));
        Assert.Equal(WorkerStatus.Stopped, worker.Status);
    }

    [Fact]
    public void should_return_the_slot_after_a_failed_export()
    {
        var worker = new ExportWorker(sink);
        var slot = worker.TryRegister()!;
        var sampler = new ExportSampler(target.Hub, slot);
        sink.Failure = new ApplicationException("sink");
        sampler.Sample();
        WaitForCompletion(slot);
        sink.Failure = null;

        sampler.Sample();

        Assert.Equal(2, sink.TakeNext().Sequence);
        Assert.Equal(1, worker.FailedBatches);
        Assert.Equal(0, sampler.SkippedTicks);
        worker.Stop();
    }

    [Fact]
    public void should_refuse_more_samplers_than_slots_until_one_stops()
    {
        var worker = new ExportWorker(sink);
        var sampler = new ExportSampler(target.Hub, worker.TryRegister()!);
        Assert.Null(worker.TryRegister());

        sampler.Stop();

        Assert.Equal(1, sink.TakeNext().Sequence);
        Assert.True(SpinWait.SpinUntil(() => worker.TryRegister() != null, WaitLimit));
        worker.Stop();
    }

    [Fact]
    public void should_export_the_submitted_batches_before_it_ends()
    {
        var worker = new ExportWorker(sink, 2);
        var first = new ExportSampler(target.Hub, worker.TryRegister()!);
        var second = new ExportSampler(target.Hub, worker.TryRegister()!);
        sink.IsBlocked = true;
        first.Sample();
        sink.WaitForStart();
        second.Sample();

        worker.Stop();
        Assert.Equal(WorkerStatus.Stopping, worker.Status);
        Assert.Null(worker.TryRegister());
        sink.Release();

        Assert.True(worker.WaitForEnd(WaitLimit));
        Assert.Equal(2, sink.WaitingCount);
        first.Sample();
        Assert.Equal(1, first.SkippedTicks);
    }
}
