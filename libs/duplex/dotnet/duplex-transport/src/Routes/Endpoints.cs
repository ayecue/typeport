#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

internal sealed class EndpointTable
{
    private readonly Dictionary<ulong, EndpointRegistration> endpoints = new();
    private readonly TransportWriter writer;
    private readonly ShutdownSignal shutdown;

    public EndpointTable(TransportWriter writer, ShutdownSignal shutdown)
    {
        this.writer = writer;
        this.shutdown = shutdown;
    }

    public int Count => endpoints.Count;

    public bool IsEmpty => endpoints.Count == 0;

    public bool IsStarted { get; private set; }

    public bool IsReady { get; private set; }

    public void Publish(Hub hub)
    {
        IsReady = true;
        if (IsStarted)
            ScheduleStartup(hub);
    }

    public void Start(Hub hub)
    {
        IsStarted = true;
        ScheduleStartup(hub);
    }

    private void ScheduleStartup(Hub hub)
    {
        foreach (var registration in endpoints.Values)
            registration.ScheduleStartup(hub);
    }

    public IEndpoint? Find(uint channel, Role role) =>
        IsReady
        && endpoints.TryGetValue(GetKey(channel, role), out var registration)
        && registration.IsRoutable
            ? registration.Endpoint
            : null;

    private static ulong GetKey(uint channel, Role role) => (ulong)channel * 2 + (ulong)role;

    public EndpointRegistration Reserve(uint channel, Role role, IEndpoint endpoint)
    {
        var key = GetKey(channel, role);
        if (endpoints.ContainsKey(key))
        {
            throw new InvalidOperationException(
                $"the transport already has a {role} of the channel {channel}"
            );
        }
        var registration = new EndpointRegistration(this, key, endpoint, shutdown);
        endpoints[key] = registration;
        return registration;
    }

    public void Remove(ulong key, EndpointRegistration registration, bool flush)
    {
        if (!endpoints.TryGetValue(key, out var current) || current != registration)
            return;
        endpoints.Remove(key);
        if (flush)
            writer.FlushAll();
        else
            CheckShutdown();
    }

    public void CheckShutdown()
    {
        if (IsEmpty)
            shutdown.Schedule();
    }

    public bool HasPendingPeerClose()
    {
        foreach (var registration in endpoints.Values)
            if (registration.Endpoint.HasPendingPeerClose)
                return true;
        return false;
    }

    public void CloseAll(ErrorCode reason, bool disconnect, bool deferPeerClose = false)
    {
        var failure = new CallbackFailure();
        foreach (var registration in new List<EndpointRegistration>(endpoints.Values))
        {
            var endpoint = registration.Endpoint;
            if (deferPeerClose && endpoint.HasPendingPeerClose)
                continue;
            try
            {
                if (disconnect)
                    endpoint.HandleDisconnect();
                else
                    endpoint.Close(reason);
            }
            catch (Exception error)
            {
                failure.Add(error);
            }
        }
        failure.ThrowOnFailure();
    }
}
