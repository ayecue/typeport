namespace Typeport.Duplex.Example.Export.Tests.Support.Batches;

internal static class AllocationSetup
{
    internal static long MeasureAllocation(ExportSampler sampler, ExportSlot slot, int ticks)
    {
        long byteCount = 0;
        for (var tick = 0; tick < ticks; tick++)
        {
            var before = GC.GetAllocatedBytesForCurrentThread();
            sampler.Sample();
            byteCount += GC.GetAllocatedBytesForCurrentThread() - before;
            RecordingSink.WaitForCompletion(slot);
        }
        return byteCount;
    }

    internal sealed class BatchCounter(int count) : IExportSink
    {
        public int Batches { get; private set; }

        public void Export(ExportBatch batch)
        {
            if (batch.Transports.Length != count || batch.Channels.Length != count)
                throw new InvalidOperationException("incomplete sample");
            Batches++;
        }
    }
}
