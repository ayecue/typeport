#nullable enable
namespace Typeport.Duplex;

public interface ITransportSecurity
{
    /// <summary>Applies once the handshake is complete.</summary>
    SecurityLevel Level { get; }

    bool SignsBatches { get; }

    /// <summary>One session per connection. <paramref name="core"/> is the core major.</summary>
    ISecureSession CreateSession(byte core);
}

/// <summary>Not thread-safe.</summary>
public interface ISecureSession
{
    /// <summary>The transport queues batches until the handshake completes.</summary>
    bool IsReady { get; }

    /// <summary>Returns null if the peer initiates the handshake.</summary>
    byte[]? StartHandshake();

    /// <summary>Requires <see cref="IsReady"/>.</summary>
    byte[] Seal(byte[] batch);

    /// <summary>
    /// Both outputs are null for an ignored batch. Returns false on failed authentication, which
    /// terminates the transport.
    /// </summary>
    bool TryReceive(byte[] received, out byte[]? batch, out byte[]? reply);
}
