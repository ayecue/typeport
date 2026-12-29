using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.IO.Stream;

namespace Typeport.Duplex.Client.Driver.Stream.Tests;

public class ConnectTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_connect_a_client_driver(bool byName)
    {
        var token = TestContext.Current.CancellationToken;
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var endpoint = (IPEndPoint)listener.LocalEndpoint;

        using var driver = byName
            ? await ClientStreamDriver.ConnectAsync("127.0.0.1", endpoint.Port, token)
            : await ClientStreamDriver.ConnectAsync(endpoint, token);
        using var peer = await listener.AcceptTcpClientAsync(token);
        driver.Dispose();

        Assert.Equal("tcp", driver.Name);
        Assert.Equal(DriverRoles.Client, driver.Roles);
        Assert.Equal(0, await peer.GetStream().ReadAsync(new byte[1], token));
    }

    [Fact]
    public async Task should_pass_on_a_refused_connection()
    {
        var token = TestContext.Current.CancellationToken;
        IPEndPoint endpoint;
        using (var listener = new TcpListener(IPAddress.Loopback, 0))
        {
            listener.Start();
            endpoint = (IPEndPoint)listener.LocalEndpoint;
        }

        var error = await Assert.ThrowsAnyAsync<SocketException>(() =>
            ClientStreamDriver.ConnectAsync(endpoint, token)
        );

        Assert.Equal(SocketError.ConnectionRefused, error.SocketErrorCode);
    }

    [Fact]
    public async Task should_not_connect_after_a_cancellation()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            ClientStreamDriver.ConnectAsync(
                (IPEndPoint)listener.LocalEndpoint,
                new CancellationToken(true)
            )
        );

        Assert.False(listener.Pending());
    }

    [Fact]
    public async Task should_cancel_a_pending_connection()
    {
        var token = TestContext.Current.CancellationToken;
        using var cancellation = CancellationTokenSource.CreateLinkedTokenSource(token);
        // RFC 5737 reserves this address, so nothing responds.
        var connection = ClientStreamDriver.ConnectAsync(
            new IPEndPoint(IPAddress.Parse("192.0.2.1"), 9),
            cancellation.Token
        );
        if (connection.IsCompleted)
            Assert.Skip("The host rejects the reserved address immediately.");

        cancellation.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            connection.WaitAsync(TimeSpan.FromSeconds(10), token)
        );
    }

    [Fact]
    public void should_adopt_streams_as_client()
    {
        using var stream = ClientStreamDriver.CreateFromStream(new MemoryStream());
        using var tcp = ClientStreamDriver.CreateFromStream(new MemoryStream(), "tcp");
        using var stdio = ClientStreamDriver.CreateFromStdio(
            new MemoryStream(),
            new MemoryStream()
        );

        Assert.Equal(("stream", DriverRoles.Client), (stream.Name, stream.Roles));
        Assert.Equal(("tcp", DriverRoles.Client), (tcp.Name, tcp.Roles));
        Assert.Equal(("stdio", DriverRoles.Client), (stdio.Name, stdio.Roles));
    }
}
