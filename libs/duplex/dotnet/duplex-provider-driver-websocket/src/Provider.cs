#nullable enable
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Provider.Driver.WebSocket;

public static class WebSocketProvider
{
    /// <summary>Permits provider channels.</summary>
    public static WebSocketAttachment Attachment { get; } = new(DriverRoles.Provider);

    /// <summary>
    /// Permits only provider channels. For both roles call <see cref="WebSocketConnection.Prepare"/>, which describes
    /// the ownership.
    /// </summary>
    public static PreparedTransport Prepare(
        Hub hub,
        WebSocketConnection connection,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    ) => connection.Prepare(hub, new[] { Attachment }, options, security);
}
