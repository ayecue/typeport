using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Monitoring;

public class ObservationTests
{
    [Fact]
    public void should_refuse_a_recorder_that_re_enters_the_hub()
    {
        var hub = new Hub(() => 0);
        var sink = new ReentrantSink();
        var transport = new Transport(hub, new QueuingDriver(), options: new(events: sink));
        sink.Reenter = () => transport.Receive([1]);

        Assert.Throws<InvalidOperationException>(transport.Disconnect);

        Assert.True(hub.IsCurrent);
    }

    [Fact]
    public void should_restore_the_owner_after_an_update()
    {
        var hub = new Hub(() => 0);
        using (new ObservationScope(hub))
            Assert.False(hub.IsCurrent);

        Assert.True(hub.IsCurrent);
    }

    [Fact]
    public void should_refuse_an_update_off_the_owner()
    {
        var hub = new Hub(() => 0);
        Exception? error = null;
        var thread = new Thread(() =>
            error = Record.Exception(() =>
            {
                using var scope = new ObservationScope(hub);
            })
        );
        thread.Start();
        thread.Join();

        Assert.IsType<InvalidOperationException>(error);
        Assert.True(hub.IsCurrent);
    }

    [Fact]
    public void should_ship_no_collector_with_the_core()
    {
        foreach (
            var type in new[]
            {
                typeof(ProtocolDefinition),
                typeof(Transport),
                typeof(DuplexChannel),
            }
        )
        {
            Assert.DoesNotContain(
                type.Assembly.GetTypes(),
                member => member.Namespace?.Contains("Diagnostics") == true
            );
            Assert.DoesNotContain(
                type.Assembly.GetReferencedAssemblies(),
                name => name.Name!.Contains("Metrics") || name.Name.Contains("EventLog")
            );
        }
    }
}
