#nullable enable
namespace Typeport.Duplex.Security;

public enum SecurityRole
{
    /// <summary>Sends the first message of the handshake.</summary>
    Initiator,
    Responder,
}
