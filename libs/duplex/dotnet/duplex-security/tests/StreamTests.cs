using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.Client.Driver.Stream;
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.Security.Tests.Support;
using Typeport.Duplex.TestSupport.Vault.Client;
using Typeport.Duplex.TestSupport.Vault.Provider;
using static Typeport.Duplex.Security.Tests.Support.SecuritySetup;

namespace Typeport.Duplex.Security.Tests;

public class StreamTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_exchange_authenticated_requests_over_tcp(bool signsBatches)
    {
        var cancellation = TestContext.Current.CancellationToken;
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var client = await ClientStreamDriver.ConnectAsync(
            (IPEndPoint)listener.LocalEndpoint,
            cancellation
        );
        using var provider = ProviderStreamDriver.CreateFromTcpClient(
            await listener.AcceptTcpClientAsync(cancellation)
        );
        var hub = new Hub();
        using var server = provider.Prepare(hub, security: CreateProvider(signsBatches));
        using var owner = client.Prepare(hub, security: CreateClient(signsBatches));
        var keeper = new KeeperChannel(server.Transport, new Keeper());
        var asker = new AskerChannel(owner.Transport);
        server.Start();
        owner.Start();

        var name = new string('a', 60_000);
        var response = asker.RevealAsync(new(name), cancellation);
        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    hub.RunReadyWork();
                    return response.IsCompleted;
                },
                TimeSpan.FromSeconds(10)
            )
        );
        Assert.Equal(name, await response);
        Assert.NotNull(keeper.Connection);
        Assert.Equal(keeper.Connection, asker.Connection);
    }
}
