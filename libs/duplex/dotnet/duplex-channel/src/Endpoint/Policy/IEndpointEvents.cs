#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Role callbacks run synchronously on the hub owner. Input and writer scopes expire when the callback returns.</summary>
public interface IEndpointEvents
{
    OpeningState OpeningState { get; }
    bool Reopens { get; }
    void Prepare(EndpointPreparation preparation);
    void Start(EndpointTurn turn);
    void HandleInput(HandshakeInput input);
    void HandleCheck();
    void Activate(SessionActivation activation);
    void HandleRetirement(EndpointTurn turn);
    void Detach();
}
