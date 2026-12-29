using System.Threading;

namespace Typeport.Duplex.Example.Export;

/// <summary>
/// The single batch between one sampler and the worker. The sampler owns it until <see cref="Submit"/>, and again after
/// the worker completes it. Neither side takes a lock, so a preempted worker cannot delay a hub.
/// </summary>
public sealed class ExportSlot
{
    private const int Available = 0;
    private const int Reserved = 1;
    private const int Submitted = 2;

    private readonly ExportWorker worker;
    private readonly ExportBatch batch = new ExportBatch();
    private int state;
    private volatile bool isReleased;

    internal ExportSlot(ExportWorker worker) => this.worker = worker;

    /// <summary>The worker has not finished the last batch.</summary>
    public bool IsSubmitted => Volatile.Read(ref state) == Submitted;

    internal bool IsReserved => Volatile.Read(ref state) == Reserved;

    internal bool CanRegister => !isReleased && worker.Status == WorkerStatus.Running;

    internal bool IsReleased => isReleased;

    internal ExportBatch Batch => batch;

    /// <summary>Returns null while the worker has the batch or accepts none.</summary>
    internal ExportBatch? TryReserve()
    {
        if (
            !CanRegister
            || Interlocked.CompareExchange(ref state, Reserved, Available) != Available
        )
            return null;
        // Publish the reservation before checking for a concurrent stop. Either we cancel it
        // here or the worker must see it on its last pass.
        if (CanRegister)
            return batch;
        Cancel();
        return null;
    }

    internal void Cancel()
    {
        Volatile.Write(ref state, Available);
        worker.Wake();
    }

    internal void Submit()
    {
        Volatile.Write(ref state, Submitted);
        worker.Wake();
    }

    internal void Complete()
    {
        batch.Clear();
        Volatile.Write(ref state, Available);
    }

    /// <summary>Lets another sampler register once the worker has finished the last batch.</summary>
    internal void Release()
    {
        isReleased = true;
        worker.Wake();
    }
}
