#nullable enable
namespace Typeport.Duplex;

public enum HandshakeState
{
    /// <summary>The provider can accept a client.</summary>
    Idle,

    /// <summary>The client has no response to its <c>Open</c> yet.</summary>
    InFlight,

    /// <summary>The provider's application has not decided about a client yet, or its reply is being prepared.</summary>
    Validating,

    /// <summary>The <c>Open</c> of a client or the reply of a provider waits for capacity.</summary>
    Processing,

    Success,
}
