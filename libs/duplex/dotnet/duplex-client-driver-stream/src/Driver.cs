#nullable enable
using System;
using System.Net;
using System.Net.Sockets;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Stream;

namespace Typeport.Duplex.Client.Driver.Stream;

/// <summary>
/// Creates stream drivers for client channels. Call <see cref="StreamDriver.Prepare"/> on the hub's owner, attach the
/// channels and then start the transport.
/// </summary>
public static class ClientStreamDriver
{
    /// <summary>Can complete on any thread. Cancellation closes the socket.</summary>
    public static Task<StreamDriver> ConnectAsync(
        string host,
        int port,
        CancellationToken cancellation = default
    ) => ConnectAsync(new TcpClient(), client => client.ConnectAsync(host, port), cancellation);

    /// <inheritdoc cref="ConnectAsync(string, int, CancellationToken)"/>
    public static Task<StreamDriver> ConnectAsync(
        IPEndPoint endpoint,
        CancellationToken cancellation = default
    ) =>
        ConnectAsync(
            new TcpClient(endpoint.AddressFamily),
            client => client.ConnectAsync(endpoint.Address, endpoint.Port),
            cancellation
        );

    /// <inheritdoc cref="StreamDriver.CreateFromTcpClient"/>
    public static StreamDriver CreateFromTcpClient(TcpClient client) =>
        StreamDriver.CreateFromTcpClient(client, DriverRoles.Client);

    /// <inheritdoc cref="StreamDriver.CreateFromStream(System.IO.Stream, DriverRoles)"/>
    public static StreamDriver CreateFromStream(System.IO.Stream stream) =>
        StreamDriver.CreateFromStream(stream, DriverRoles.Client);

    /// <inheritdoc cref="StreamDriver.CreateFromStream(System.IO.Stream, DriverRoles, string)"/>
    public static StreamDriver CreateFromStream(System.IO.Stream stream, string flavour) =>
        StreamDriver.CreateFromStream(stream, DriverRoles.Client, flavour);

    /// <inheritdoc cref="StreamDriver.CreateFromStdio"/>
    public static StreamDriver CreateFromStdio(System.IO.Stream input, System.IO.Stream output) =>
        StreamDriver.CreateFromStdio(input, output, DriverRoles.Client);

    private static async Task<StreamDriver> ConnectAsync(
        TcpClient client,
        Func<TcpClient, Task> connect,
        CancellationToken cancellation
    )
    {
        try
        {
            cancellation.ThrowIfCancellationRequested();
            // netstandard2.1 has no cancelable connect.
            using (cancellation.Register(client.Dispose))
            {
                await connect(client).ConfigureAwait(false);
            }
            cancellation.ThrowIfCancellationRequested();
            return CreateFromTcpClient(client);
        }
        catch (Exception error)
        {
            client.Dispose();
            if (cancellation.IsCancellationRequested && !(error is OperationCanceledException))
                throw new OperationCanceledException(
                    "The connection attempt was canceled.",
                    error,
                    cancellation
                );
            throw;
        }
    }
}
