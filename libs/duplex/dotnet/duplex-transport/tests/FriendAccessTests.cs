using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public class FriendAccessTests
{
    [Fact]
    public void should_list_an_implemented_method_without_a_call()
    {
        var references = CoreReferenceCheck.FindReferences(typeof(ScheduledTransport).Assembly);
        Assert.Contains(
            "Typeport.Duplex.Internal.Scheduler.IScheduledTransport: Boolean HasWork()",
            references
        );
    }
}
