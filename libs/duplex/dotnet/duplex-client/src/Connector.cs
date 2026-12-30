#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Client;

internal sealed class ClientConnector : IEndpointHandler, ICoreMismatchHandler
{
    private readonly ProtocolDefinition protocol;
    private readonly AckVerification verification;
    private object? payload;
    private HandshakeMessage? open;
    private HealthCheck? health;
    private HandshakeRetry? retry;

    public ClientConnector(ProtocolDefinition protocol, object? payload)
    {
        this.protocol = protocol;
        this.payload = payload;
        verification = new AckVerification(protocol);
    }

    public object? AckPayload { get; private set; }
    public object? DenialPayload { get; private set; }
    public VersionRefusal? VersionRefusal { get; private set; }
    public event Action<ActiveConnection>? OnAck;
    public bool Reopens => false;
    public HandshakeState HandshakeState =>
        retry?.IsWaiting == true ? HandshakeState.Processing : HandshakeState.InFlight;

    public void Prepare(EndpointPreparation preparation)
    {
        health = preparation.HealthCheck;
        open = InitRequest.Create(preparation, protocol, payload);
        payload = null;
    }

    public void Start(EndpointTurn turn)
    {
        retry = new HandshakeRetry(turn.Begin(open!), health);
        open = null;
        retry.Send();
    }

    public void HandleInput(HandshakeInput input)
    {
        var message = input.Message;
        var current = retry;
        if (current == null || !input.IsCurrent())
            return;
        switch (message.Kind)
        {
            case FrameKind.Listen:
                HandleListen(input, current);
                break;
            case FrameKind.Ack when message.Id == current.Id:
                HandleAck(input);
                break;
            case FrameKind.Refuse when message.Id == current.Id:
                HandleRefusal(input);
                break;
        }
    }

    public void HandleCoreMismatch(byte peerCore) =>
        VersionRefusal = VersionRefusal.CreateForCore(peerCore);

    public void HandleCheck() => retry?.Check();

    public void HandleRetirement(EndpointTurn turn) { }

    public void Detach()
    {
        payload = null;
        open = null;
        retry = null;
    }

    public void Activate(SessionActivation activation)
    {
        retry = null;
        activation.Publish(OnAck);
    }

    private void HandleListen(HandshakeInput input, HandshakeRetry current)
    {
        HandleCoreMismatch((byte)input.Message.Core.Major);
        if (VersionRefusal == null)
        {
            current.Send();
            return;
        }
        // A provider with a different core major cannot decode the Open.
        input.TryClose(ErrorCode.VersionMismatch);
    }

    private void HandleAck(HandshakeInput input)
    {
        var failure = verification.Verify(input, out var value);
        if (!input.IsCurrent())
            return;
        if (failure is ErrorCode reason)
        {
            input.TryClose(reason);
            return;
        }
        // The channel drains preconnection work synchronously after publishing the session.
        AckPayload = value;
        if (!input.TryInstall())
            AckPayload = null;
    }

    private void HandleRefusal(HandshakeInput input)
    {
        var refusal = input.Message;
        var denial = refusal.Reason == ErrorCode.Denial ? DecodeDenial(input) : null;
        if (!input.IsCurrent())
            return;
        DenialPayload = denial;
        VersionRefusal = VersionRefusal.Create(refusal, protocol.Version);
        input.TryClose(refusal.Reason);
    }

    private static object? DecodeDenial(HandshakeInput input)
    {
        try
        {
            return input.DecodeReply();
        }
        catch (Exception) when (input.CanHandleFailure())
        {
            // The reason of the refusal still applies.
            return null;
        }
    }
}
