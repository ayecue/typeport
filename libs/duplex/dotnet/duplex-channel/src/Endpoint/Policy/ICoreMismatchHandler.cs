#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Optional interface of an <see cref="IEndpointHandler"/>.</summary>
public interface ICoreMismatchHandler
{
    /// <summary>Called before the channel closes if the batch of the failed secure handshake has another core major.</summary>
    void HandleCoreMismatch(byte peerCore);
}
