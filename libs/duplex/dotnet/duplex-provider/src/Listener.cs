#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class ProviderListener : IEndpointEvents
{
    private readonly OpenAcceptance acceptance;
    private DeferredInput? deferred;

    public ProviderListener(ProtocolDefinition protocol, IConnectionHandler? handler)
    {
        if ((protocol.Handshake != null) != (handler != null))
            throw new ArgumentException(
                "Supply a connection handler exactly when the protocol declares a handshake",
                nameof(handler)
            );
        var decisions =
            handler == null ? null : new HandshakeDecisions(protocol.Handshake!, handler);
        acceptance = new OpenAcceptance(new VersionNegotiation(protocol), decisions);
    }

    public event Action<ActiveConnection>? OnAck;
    public bool Reopens => true;
    public OpeningState OpeningState => acceptance.OpeningState;

    public void Prepare(EndpointPreparation preparation) { }

    public void Start(EndpointTurn turn) => turn.TryListen();

    public void HandleInput(HandshakeInput input)
    {
        if (input.Message.Kind != FrameKind.Open)
            return;
        // The same retirement covers both the queued delivery barrier and cancellation callbacks.
        if (input.IsRetiring)
            deferred ??= input.Defer();
        else if (deferred == null && input.IsCurrent())
            acceptance.Accept(input);
    }

    public void HandleCheck() { }

    public void Activate(SessionActivation activation) => activation.Publish(OnAck);

    public void HandleRetirement(EndpointTurn turn)
    {
        acceptance.Reset();
        var next = deferred;
        deferred = null;
        if (next != null)
            turn.TryResume(next);
        turn.TryListen();
    }

    public void Detach()
    {
        acceptance.Reset();
        deferred = null;
    }
}
