using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

using Client = TestSupport.Calculator.Client;

public class ReverseCallTests
{
    [Fact]
    public async Task should_respond_to_the_provider_during_a_call_of_the_client()
    {
        var transports = new TransportPair();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        var router = new Calculator();
        var user = new UserChannel(transports.Local, new User(), options);
        router.Channel = new CalculatorChannel(transports.Remote, router, options);
        var sum = user.AddAsync(new Client.Add(2, 3), TestContext.Current.CancellationToken);
        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    transports.Run();
                    return sum.IsCompleted;
                },
                TimeSpan.FromSeconds(5)
            )
        );
        Assert.Equal(5, await sum);
    }
}
