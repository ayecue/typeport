#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

/// <summary>Reserves the key of an endpoint, which receives nothing until it is published.</summary>
internal sealed class EndpointRegistration
{
    private readonly EndpointTable endpoints;
    private readonly ulong key;
    private readonly ShutdownSignal shutdown;
    private Action? startup;

    public EndpointRegistration(
        EndpointTable endpoints,
        ulong key,
        IEndpoint endpoint,
        ShutdownSignal shutdown
    )
    {
        this.endpoints = endpoints;
        this.key = key;
        this.shutdown = shutdown;
        Endpoint = endpoint;
    }

    public IEndpoint Endpoint { get; }

    public bool IsRoutable { get; private set; }

    public void Activate(Hub hub, bool isSecure, Action start)
    {
        if (hub.IsStopping)
            throw hub.CreateRefusal();
        IsRoutable = isSecure;
        startup = start;
        ScheduleStartup(hub);
        shutdown.HandleAttach();
    }

    public void ScheduleStartup(Hub hub)
    {
        if (startup == null || !endpoints.IsStarted || (IsRoutable && !endpoints.IsReady))
            return;
        if (!hub.TryPost(startup))
            throw hub.CreateRefusal();
        startup = null;
    }

    public void Cancel() => endpoints.Remove(key, this, flush: false);

    public void Release() => endpoints.Remove(key, this, flush: true);
}
