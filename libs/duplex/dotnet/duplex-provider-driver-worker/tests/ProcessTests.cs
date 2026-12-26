using System.Diagnostics;
using Typeport.Duplex.Client.Driver.Worker;
using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.Worker.Child;
using static Typeport.Duplex.Provider.Driver.Worker.Tests.ProcessSetup;

namespace Typeport.Duplex.Provider.Driver.Worker.Tests;

public sealed class ProcessTests
{
    [Fact]
    public void should_validate_the_pipes_and_role_before_launching_the_child()
    {
        var invalid = new ProcessStartInfo("invalid-worker-executable");
        Assert.Throws<ArgumentException>(() =>
            ClientWorkerDriver.PrepareProcess(new Hub(), invalid)
        );
        invalid.RedirectStandardInput = true;
        invalid.RedirectStandardOutput = true;
        invalid.RedirectStandardError = true;
        Assert.Throws<ArgumentException>(() =>
            ProviderWorkerDriver.PrepareProcess(new Hub(), invalid)
        );
        invalid.RedirectStandardError = false;
        var stopped = new Hub();
        stopped.Stop();
        Assert.Throws<InvalidOperationException>(() =>
            ClientWorkerDriver.PrepareProcess(stopped, invalid)
        );
        Assert.Throws<ArgumentException>(() =>
            ProviderWorkerDriver.PrepareProcess(
                new Hub(),
                invalid,
                additional: ProviderWorkerDriver.Attachment
            )
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_terminate_the_owned_child_on_disposal(bool started)
    {
        using var child = new IdleChild(CreateChild("idle"));
        using (var owner = ClientWorkerDriver.PrepareProcess(new Hub(), child.StartInfo))
        {
            if (started)
                owner.Start();
            child.Capture();
        }
        await child.WaitForExitAsync();
    }

    [Fact]
    public async Task should_terminate_the_child_if_transport_preparation_fails()
    {
        using var child = new IdleChild(CreateChild("idle"));
        var options = new TransportOptions(new FailingObserver(child));
        Assert.Throws<InvalidOperationException>(() =>
            ProviderWorkerDriver.PrepareProcess(new Hub(), child.StartInfo, options)
        );
        await child.WaitForExitAsync();
    }

    [Fact]
    public async Task should_call_a_child_provider_over_binary_standard_io()
    {
        var hub = new Hub();
        using var owner = ClientWorkerDriver.PrepareProcess(hub, CreateChild("provider"));
        var route = new EndpointRoute(owner.Transport, 1, Role.Client, Capabilities.Persistent);
        Assert.Equal("stdio", route.DriverName);
        Assert.Throws<InvalidOperationException>(() =>
            new CalculatorChannel(owner.Transport, new Program.Arithmetic())
        );
        var check = TestSupport
            .Login
            .Client
            .Login
            .Definition
            .Flavours[route.DriverName]
            .HealthCheck;
        Assert.Equal(1000u, check!.Interval);
        Assert.Equal(7u, check.CloseThreshold);
        var client = new UserChannel(owner.Transport, new UserRouter());
        owner.Start();
        var result = client.AddAsync(
            new TestSupport.Calculator.Client.Add(40, 2),
            TestContext.Current.CancellationToken
        );
        RunUntil(hub, () => result.IsCompleted);
        Assert.Equal(42L, await result);
    }

    [Fact]
    public void should_serve_a_child_client_and_observe_its_exit()
    {
        var hub = new Hub();
        using var owner = ProviderWorkerDriver.PrepareProcess(hub, CreateChild("client"));
        Assert.Throws<InvalidOperationException>(() =>
            new UserChannel(owner.Transport, new UserRouter())
        );
        var arithmetic = new Program.Arithmetic();
        _ = new CalculatorChannel(owner.Transport, arithmetic);
        owner.Start();
        RunUntil(hub, () => owner.Transport.EndReason != null);
        Assert.Equal(1, arithmetic.Calls);
        Assert.Equal(ErrorCode.ConnectionLoss, owner.Transport.EndReason);
    }
}
