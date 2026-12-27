#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

public sealed class EndpointTurn
{
    private readonly EndpointPolicy policy;
    private readonly long revision;
    private readonly bool isStart;
    private bool expired;
    private bool announced;

    internal EndpointTurn(EndpointPolicy policy, bool isStart)
    {
        this.policy = policy;
        revision = policy.Revision;
        this.isStart = isStart;
    }

    internal void Expire() => expired = true;

    private bool IsCurrent()
    {
        policy.VerifyOwner();
        return !expired && policy.Revision == revision && policy.IsIdle;
    }

    public HandshakeAttempt Begin(HandshakeMessage request)
    {
        if (
            !IsCurrent()
            || !isStart
            || policy.Role != Role.Client
            || request.Owner != policy
            || request.Kind != FrameKind.Open
        )
            throw new InvalidOperationException("No matching client startup");
        return policy.Begin(new HandshakeAttempt(policy, request));
    }

    public ControlResult TryListen()
    {
        if (!IsCurrent() || announced || policy.Role != Role.Provider)
            return ControlResult.Stale;
        announced = true;
        return policy.TryWrite(new Control(FrameKind.Listen), IsCurrent);
    }

    public bool TryResume(DeferredInput input)
    {
        if (
            !IsCurrent()
            || isStart
            || input.Owner != policy
            || input.Generation != policy.Lifecycle.Generation
            || input.Consumed
        )
            return false;
        input.Consumed = true;
        policy.Receive(input.Control, 0);
        return true;
    }
}
