#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class ProviderListener : IEndpointHandler
{
    private readonly HandshakeAcceptance acceptance;
    private DeferredInput? deferredInput;

    public ProviderListener(
        ProtocolDefinition protocol,
        IConnectionHandler? handler,
        IReadOnlyList<IMigrationFactory>? migrations = null
    )
    {
        if ((protocol.Handshake != null) != (handler != null))
            throw new ArgumentException(
                "Supply a connection handler exactly when the protocol declares a handshake",
                nameof(handler)
            );
        var table = new MigrationTable(protocol, migrations);
        var decisions =
            handler == null ? null : new HandshakeValidationHandler(protocol.Handshake!, handler);
        acceptance = new HandshakeAcceptance(new VersionNegotiation(protocol, table), decisions);
    }

    public event Action<ActiveConnection>? OnAck;
    public bool Reopens => true;
    public HandshakeState HandshakeState => acceptance.HandshakeState;

    public void Prepare(EndpointPreparation preparation) { }

    public void Start(EndpointTurn turn) => turn.TryListen();

    public void HandleInput(HandshakeInput input)
    {
        if (input.Message.Kind != FrameKind.Open)
            return;
        // The same retirement covers both the queued delivery barrier and cancellation callbacks.
        if (input.IsRetiring)
            deferredInput ??= input.Defer();
        else if (deferredInput == null && input.IsCurrent())
            acceptance.Accept(input);
    }

    public void HandleCheck() { }

    public void Activate(SessionActivation activation) => activation.Publish(OnAck);

    public void HandleRetirement(EndpointTurn turn)
    {
        acceptance.Reset();
        var next = deferredInput;
        deferredInput = null;
        if (next != null)
            turn.TryResume(next);
        turn.TryListen();
    }

    public void Detach()
    {
        acceptance.Reset();
        deferredInput = null;
    }
}
