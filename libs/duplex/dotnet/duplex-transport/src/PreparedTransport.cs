#nullable enable
using System;

namespace Typeport.Duplex;

/// <summary>Register channels on the hub owner before starting the connection.</summary>
public sealed class PreparedTransport : IDisposable
{
    internal PreparedTransport(Transport transport) => Transport = transport;

    public Transport Transport { get; }

    /// <summary>Binds the driver once. It may deliver records or disconnect synchronously.</summary>
    public void Start() => Transport.Start();

    /// <summary>Aborts the connection on the hub owner, including a partially configured one.</summary>
    public void Dispose() => Transport.Abort();
}
