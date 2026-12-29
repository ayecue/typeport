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
