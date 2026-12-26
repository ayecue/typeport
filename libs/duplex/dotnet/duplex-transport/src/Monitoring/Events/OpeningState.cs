#nullable enable
namespace Typeport.Duplex;

public enum OpeningState
{
    /// <summary>The provider can accept a client.</summary>
    Listening,

    /// <summary>The client has no response to its <c>Open</c> yet.</summary>
    Opening,

    /// <summary>The provider's application has not decided about a client yet, or its reply is being prepared.</summary>
    WaitingForDecision,

    /// <summary>The <c>Open</c> of a client or the reply of a provider waits for capacity.</summary>
    WaitingForOutput,

    Active,
}
