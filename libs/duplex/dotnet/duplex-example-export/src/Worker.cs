using System;
using System.Threading;

namespace Typeport.Duplex.Example.Export;

/// <summary>
/// Exports the batches of a fixed number of samplers on one background thread of low priority. Share it between the
/// hubs of an application. Its thread never prevents the process from exiting.
/// </summary>
public sealed class ExportWorker
{
    private readonly IExportSink sink;
    private readonly ExportSlot?[] slots;
    private readonly AutoResetEvent wakeup = new AutoResetEvent(false);
    private readonly ManualResetEvent end = new ManualResetEvent(false);
    private int status = (int)WorkerStatus.Running;
    private long failedBatches;

    public ExportWorker(IExportSink sink, int maxSamplers = 1)
    {
        if (maxSamplers < 1)
            throw new ArgumentOutOfRangeException(nameof(maxSamplers));
        this.sink = sink;
        slots = new ExportSlot?[maxSamplers];
        try
        {
            var thread = new Thread(Run) { IsBackground = true, Name = "duplex export" };
            LowerPriority(thread);
            thread.Start();
        }
        catch (Exception error)
            when (error is NotSupportedException || error is ThreadStartException)
        {
            status = (int)WorkerStatus.Unavailable;
            end.Set();
        }
    }

    public WorkerStatus Status => (WorkerStatus)Volatile.Read(ref status);

    /// <summary>Batches whose export threw an exception. Their events are lost.</summary>
    public long FailedBatches => Interlocked.Read(ref failedBatches);

    /// <summary>Returns null if every slot is taken or the worker does not run. Accepts any thread.</summary>
    public ExportSlot? TryRegister()
    {
        if (Status != WorkerStatus.Running)
            return null;
        var slot = new ExportSlot(this);
        for (var index = 0; index < slots.Length; index++)
        {
            if (Interlocked.CompareExchange(ref slots[index], slot, null) != null)
                continue;
            if (Status == WorkerStatus.Running)
                return slot;
            Volatile.Write(ref slots[index], null);
            return null;
        }
        return null;
    }

    /// <summary>Refuses new batches and returns at once, even while the sink blocks.</summary>
    public void Stop()
    {
        Interlocked.CompareExchange(
            ref status,
            (int)WorkerStatus.InactiveTransition,
            (int)WorkerStatus.Running
        );
        Wake();
    }

    /// <summary>Returns false if the submitted batches took longer. Never call it on a hub's or a game's thread.</summary>
    public bool WaitForEnd(TimeSpan limit) => end.WaitOne(limit);

    internal void Wake() => wakeup.Set();

    private void Run()
    {
        bool canStop;
        do
        {
            wakeup.WaitOne();
            canStop = Status == WorkerStatus.InactiveTransition;
            for (var index = 0; index < slots.Length; index++)
                canStop &= TryProcess(index);
        } while (!canStop);
        Volatile.Write(ref status, (int)WorkerStatus.Stopped);
        end.Set();
    }

    private bool TryProcess(int index)
    {
        var slot = Volatile.Read(ref slots[index]);
        if (slot == null)
            return true;
        // Read first: a sampler submits its last batch before it releases the slot.
        var isReleased = slot.IsReleased;
        // A reservation can become a submission between reads. Both Submit and Cancel wake us.
        if (slot.IsReserved)
            return false;
        if (slot.IsSubmitted)
            Export(slot);
        if (isReleased)
            Volatile.Write(ref slots[index], null);
        return true;
    }

    private void Export(ExportSlot slot)
    {
        try
        {
            sink.Export(slot.Batch);
        }
        catch (Exception)
        {
            Interlocked.Increment(ref failedBatches);
        }
        finally
        {
            slot.Complete();
        }
    }

    private static void LowerPriority(Thread thread)
    {
        try
        {
            thread.Priority = ThreadPriority.BelowNormal;
        }
        catch (NotSupportedException)
        {
            // Only a hint: the export also works at normal priority.
        }
    }
}
