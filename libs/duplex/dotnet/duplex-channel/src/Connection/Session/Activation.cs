#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

/// <summary>Rechecks the published session between subscribers, even when the peer reuses a connection number.</summary>
public sealed class SessionActivation
{
    private readonly ChannelLifecycle lifecycle;
    private readonly ActiveSession session;
    private bool published;

    internal SessionActivation(ChannelLifecycle lifecycle, ActiveSession session)
    {
        this.lifecycle = lifecycle;
        this.session = session;
    }

    internal void Notify(IEndpointHandler events)
    {
        try
        {
            events.Activate(this);
        }
        finally
        {
            published = true;
        }
    }

    public void Publish(Action<ActiveConnection>? subscribers)
    {
        lifecycle.VerifyOwner();
        if (published || subscribers == null)
            return;
        published = true;
        foreach (Action<ActiveConnection> callback in subscribers.GetInvocationList())
        {
            if (!lifecycle.IsCurrent(session))
                break;
            callback(session.Metadata);
        }
    }
}
