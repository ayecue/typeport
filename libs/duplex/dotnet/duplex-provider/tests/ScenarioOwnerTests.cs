using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public class ScenarioOwnerTests
{
    [Fact]
    public void should_measure_dispatch_time_on_the_scenario_clock()
    {
        using var owner = new ScenarioOwner();
        var budget = owner.Hub.Budget;
        budget.Begin(1, TimeSpan.FromSeconds(1));

        owner.Advance(999);
        Assert.False(budget.IsExhausted());
        owner.Advance(1);
        Assert.True(budget.IsExhausted());
        budget.End();
    }
}
