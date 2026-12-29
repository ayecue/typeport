using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Example.Export.Tests.Support;
using static Typeport.Duplex.Example.Export.Tests.Support.Batches.AllocationSetup;

namespace Typeport.Duplex.Example.Export.Tests;

public class AllocationTests
{
    [Theory]
    [InlineData(1)]
    [InlineData(32)]
    public void should_allocate_nothing_on_the_owner_when_sampling(int count)
    {
        var target = new MonitoredHub();
        var sink = new BatchCounter(count);
        var worker = new ExportWorker(sink);
        var slot = worker.TryRegister()!;
        var sampler = new ExportSampler(target.Hub, slot);
        var transports = new Transport[count];
        try
        {
            for (var index = 0; index < count; index++)
            {
                var transport = transports[index] = target.CreateTransport();
                var channel = target.Connect(transport);
                Assert.True(channel.TryGetMetrics(out var metrics));
                Assert.NotNull(sampler.TryRegister(transport));
                Assert.NotNull(sampler.TryRegister(metrics));
            }

            MeasureAllocation(sampler, slot, 20);
            var byteCount = MeasureAllocation(sampler, slot, 200);

            Assert.Equal(0, byteCount);
            Assert.Equal(0, sampler.SkippedTicks);
            Assert.Equal(0, worker.FailedBatches);
            Assert.Equal(220, sink.Batches);
            GC.KeepAlive(transports);
        }
        finally
        {
            worker.Stop();
        }
    }
}
