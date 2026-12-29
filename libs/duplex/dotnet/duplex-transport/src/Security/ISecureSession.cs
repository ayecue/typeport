#nullable enable
namespace Typeport.Duplex;

/// <summary>Not thread-safe.</summary>
public interface ISecureSession
{
    /// <summary>The transport queues batches until the handshake completes.</summary>
    bool IsReady { get; }

    /// <summary>Returns null if the peer initiates the handshake.</summary>
    byte[]? StartHandshake();

    /// <summary>
    /// Requires <see cref="IsReady"/>. Return one protected record for the committed batch.
    /// If sealing throws, the transport closes as Insecure and propagates the exception.
    /// </summary>
    byte[] Seal(byte[] batch);

    /// <summary>
    /// Both outputs are null for an ignored batch. Returns false on failed authentication, which
    /// terminates the transport.
    /// </summary>
    bool TryReceive(byte[] received, out byte[]? batch, out byte[]? reply);
}
