#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

/// <summary>The request prepared for this startup is the only control this attempt can send.</summary>
public sealed class HandshakeAttempt : EndpointAttempt
{
    internal HandshakeAttempt(EndpointPolicy policy, HandshakeMessage request)
        : base(policy, request) { }

    public void End(ErrorCode reason)
    {
        if (IsCurrent())
            policy.Lifecycle.Close(reason, false);
    }

    public bool IsCommitted { get; private set; }

    public ControlResult TryWrite()
    {
        if (!IsCurrent())
            return ControlResult.Stale;
        policy.Output.Retry.Cancel();
        return Execute(turn =>
        {
            try
            {
                return turn.TryCommit(Open);
            }
            finally
            {
                IsCommitted = turn.IsCommitted;
            }
        });
    }

    public void WaitForOutput(Action resume)
    {
        if (IsCurrent())
            policy.Output.Retry.Schedule(() =>
            {
                if (IsCurrent())
                    resume();
            });
    }
}
