using Typeport.Duplex.Client.Driver.Worker;
using Typeport.Duplex.Integration;
using Typeport.Duplex.IO.Worker;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.Worker.Child;

namespace Typeport.Duplex.Provider.Driver.Worker.Tests;

public sealed class ConnectionTests
{
    [Fact]
    public void should_freeze_both_roles_on_one_local_owner()
    {
        var (first, second) = WorkerPort.CreatePair();
        using var host = first.Prepare(
            new Hub(),
            ClientWorkerDriver.Attachment,
            ProviderWorkerDriver.Attachment
        );
        using var peer = ProviderWorkerDriver.Prepare(new Hub(), second);
        _ = new UserChannel(host.Transport, new UserRouter());
        _ = new CalculatorChannel(host.Transport, new Program.Arithmetic());
        Assert.Throws<InvalidOperationException>(() =>
            new UserChannel(peer.Transport, new UserRouter())
        );
        var route = new EndpointRoute(peer.Transport, 1, Role.Provider, Capabilities.Persistent);
        Assert.True(
            TestSupport.Login.Client.Login.Definition.Flavours[route.DriverName].WithoutHealthCheck
        );
        host.Start();
        peer.Start();
    }

    [Fact]
    public async Task should_serve_an_attached_client_from_the_host()
    {
        var host = new Hub();
        var child = new Hub();
        using var provider = ProviderWorkerDriver.PrepareHost(host, out var port);
        _ = new CalculatorChannel(provider.Transport, new Program.Arithmetic());
        using var client = ClientWorkerDriver.Prepare(child, port);
        var user = new UserChannel(client.Transport, new UserRouter());
        client.Start();
        provider.Start();
        var result = user.AddAsync(
            new TestSupport.Calculator.Client.Add(19, 23),
            TestContext.Current.CancellationToken
        );
        for (var turn = 0; turn < 16 && !result.IsCompleted; turn++)
        {
            child.RunReadyWork();
            host.RunReadyWork();
        }
        Assert.True(result.IsCompleted);
        Assert.Equal(42, await result);
    }
}
