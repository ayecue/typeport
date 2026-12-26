using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Support;

public static class AllocationMeter
{
    public static long Measure(ChunkAssembler assembler, Action action)
    {
        // A cold call can include runtime allocations. Each sample starts with an empty buffer
        // and retains the last record for the test's content and refusal checks.
        Span<long> samples = stackalloc long[5];
        for (var index = 0; index < samples.Length; index++)
        {
            assembler.Clear();
            var start = GC.GetAllocatedBytesForCurrentThread();
            action();
            samples[index] = GC.GetAllocatedBytesForCurrentThread() - start;
        }
        samples.Sort();
        return samples[samples.Length / 2];
    }
}
