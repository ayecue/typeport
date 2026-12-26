#nullable enable
using System;
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Provider.Driver.WebSocket;

public sealed class WebSocketListenerOptions
{
    /// <param name="maxConnections">
    /// Counts each connection from its upgrade until its socket is released. Further ones are refused with status 503.
    /// </param>
    /// <param name="security">Creates one session per connection.</param>
    public WebSocketListenerOptions(
        UpgradePolicy policy,
        WebSocketLimits limits,
        int maxConnections,
        TransportOptions? transport = null,
        ITransportSecurity? security = null
    )
    {
        if (maxConnections < 1)
            throw new ArgumentOutOfRangeException(nameof(maxConnections));
        Policy = policy ?? throw new ArgumentNullException(nameof(policy));
        Limits = limits ?? throw new ArgumentNullException(nameof(limits));
        MaxConnections = maxConnections;
        Transport = transport;
        Security = security;
    }

    public UpgradePolicy Policy { get; }

    public WebSocketLimits Limits { get; }

    public int MaxConnections { get; }

    public TransportOptions? Transport { get; }

    public ITransportSecurity? Security { get; }
}
