#nullable enable
using System.Net.Sockets;
using Typeport.Duplex.IO.Stream;

namespace Typeport.Duplex.Provider.Driver.Stream;

/// <summary>
/// Creates stream drivers for provider channels. Call <see cref="StreamDriver.Prepare"/> on the hub's owner, attach the
/// channels and then start the transport.
/// </summary>
public static class ProviderStreamDriver
{
    /// <inheritdoc cref="StreamDriver.CreateFromTcpClient"/>
    public static StreamDriver CreateFromTcpClient(TcpClient client) =>
        StreamDriver.CreateFromTcpClient(client, DriverRoles.Provider);

    /// <inheritdoc cref="StreamDriver.CreateFromStream(System.IO.Stream, DriverRoles)"/>
    public static StreamDriver CreateFromStream(System.IO.Stream stream) =>
        StreamDriver.CreateFromStream(stream, DriverRoles.Provider);

    /// <inheritdoc cref="StreamDriver.CreateFromStream(System.IO.Stream, DriverRoles, string)"/>
    public static StreamDriver CreateFromStream(System.IO.Stream stream, string flavour) =>
        StreamDriver.CreateFromStream(stream, DriverRoles.Provider, flavour);

    /// <inheritdoc cref="StreamDriver.CreateFromStdio"/>
    public static StreamDriver CreateFromStdio(System.IO.Stream input, System.IO.Stream output) =>
        StreamDriver.CreateFromStdio(input, output, DriverRoles.Provider);
}
