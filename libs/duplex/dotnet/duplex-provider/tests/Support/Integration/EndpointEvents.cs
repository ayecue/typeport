using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests.Integration;

internal sealed class EndpointEvents : IEndpointHandler
{
    public EndpointPreparation? Preparation { get; private set; }
    public EndpointTurn? Startup { get; private set; }
    public HandshakeInput? Input { get; private set; }
    public Action<HandshakeInput>? OnInput { get; set; }
    public HandshakeState HandshakeState => HandshakeState.Idle;
    public bool Reopens => true;

    public void Prepare(EndpointPreparation preparation) => Preparation = preparation;

    public void Start(EndpointTurn turn) => Startup = turn;

    public void HandleInput(HandshakeInput input)
    {
        Input = input;
        OnInput?.Invoke(input);
    }

    public void HandleCheck() { }

    public void Activate(SessionActivation activation) { }

    public void HandleRetirement(EndpointTurn turn) { }

    public void Detach() { }
}
