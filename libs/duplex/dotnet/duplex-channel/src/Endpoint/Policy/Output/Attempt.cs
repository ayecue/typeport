#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

/// <summary>Revoked on commit or cancellation. A numeric Open ID cannot authorize a later attempt.</summary>
public abstract class EndpointAttempt
{
    internal readonly EndpointPolicy policy;
    private bool running;
    private volatile bool revoked;

    internal EndpointAttempt(EndpointPolicy policy, HandshakeMessage open)
    {
        this.policy = policy;
        Open = open;
    }

    internal object Identity { get; } = new object();
    internal HandshakeMessage Open { get; }
    public uint Id => Open.Id;
    public bool IsRevoked => revoked;

    public bool IsCurrent()
    {
        policy.VerifyOwner();
        return policy.Attempt == this && policy.Lifecycle.GetEndReason() == null;
    }

    internal virtual void Release() => revoked = true;

    internal virtual void Cancel() { }

    internal ControlResult Execute(Func<ControlTransition, ControlResult> write)
    {
        if (running || !IsCurrent())
            return ControlResult.Stale;
        running = true;
        var turn = new ControlTransition(policy, this);
        try
        {
            return write(turn);
        }
        finally
        {
            turn.Expire();
            running = false;
        }
    }
}
