#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

/// <summary>Exists only if the channel has an observer or its transport an event sink.</summary>
internal sealed class ChannelMonitor
{
    private readonly Hub hub;
    private readonly Role role;
    private readonly IGaugeSource<ChannelOccupancy> source;
    private readonly IRouteEventSink? events;
    private bool hasEstablishedSession;
    private bool hasSession;
    private Health health;

    private ChannelMonitor(
        IGaugeSource<ChannelOccupancy> source,
        Hub hub,
        Role role,
        IChannelObserverFactory? factory,
        uint channel,
        IEventSink? sink
    )
    {
        this.source = source;
        this.hub = hub;
        this.role = role;
        using var scope = new ObservationScope(hub);
        events = sink?.CreateRoute(channel, role);
        Observer = factory?.Create(new GaugeAccess<ChannelOccupancy>(source, hub));
    }

    public IChannelObserver? Observer { get; }

    public static ChannelMonitor? Create(
        IGaugeSource<ChannelOccupancy> source,
        Hub hub,
        uint channel,
        Role role,
        IChannelObserverFactory? factory,
        IEventSink? sink
    ) =>
        factory == null && sink == null
            ? null
            : new ChannelMonitor(source, hub, role, factory, channel, sink);

    public void StartSession(VersionNumber core, VersionNumber protocol)
    {
        hasEstablishedSession = true;
        hasSession = true;
        health = Health.Healthy;
        using var scope = new ObservationScope(hub);
        Observer?.RecordSessionStart();
        events?.RecordActivation(core, protocol);
    }

    public void EndSession(ErrorCode reason)
    {
        if (!hasSession)
            return;
        hasSession = false;
        health = Health.Healthy;
        using var scope = new ObservationScope(hub);
        events?.RecordSessionEnd(reason);
        Observer?.RecordSessionEnd();
    }

    public void HandleHealth(Health health)
    {
        // A replacement session can publish the recovery of the one before it.
        if (this.health == health)
            return;
        this.health = health;
        using var scope = new ObservationScope(hub);
        Observer?.RecordHealth(health);
        if (health == Health.Unhealthy)
            events?.RecordDegradation();
        else
            events?.RecordRecovery();
    }

    public void HandleHandshakeFailure(HandshakeState state, ErrorCode? reason)
    {
        using var scope = new ObservationScope(hub);
        events?.RecordHandshakeFailure(state, reason);
    }

    public void HandleRefusal(HandshakeState state, ErrorCode reason)
    {
        using var scope = new ObservationScope(hub);
        events?.RecordRefusal(state, reason);
    }

    /// <summary>Requires the state before the cleanup.</summary>
    public void BeginClose(ErrorCode reason, HandshakeState state, bool isLocal, bool isRequested)
    {
        if (Observer != null)
        {
            var occupancy = source.ReadGauges(true);
            using var scope = new ObservationScope(hub);
            Observer.BeginClose(reason, isLocal, occupancy);
        }
        // Cleanup can end the transport and with it the events, so both precede it.
        EndSession(reason);
        if (role == Role.Client && !hasEstablishedSession && !isRequested)
            HandleHandshakeFailure(state, reason);
        else
        {
            using var scope = new ObservationScope(hub);
            events?.RecordClose(reason, state, isLocal);
        }
    }

    public void FinishClose()
    {
        using var scope = new ObservationScope(hub);
        Observer?.FinishClose();
    }

    /// <summary>Ignores the failure of a send or another operation inside a custom codec.</summary>
    public void CountInvalidNotification(Exception error)
    {
        if (error is ChannelException { Code: not ErrorCode.Invalid })
            return;
        using var scope = new ObservationScope(hub);
        Observer?.RecordInvalidNotification();
    }

    public void CountOverload(ChannelException error)
    {
        if (Observer == null || !error.IsOverload)
            return;
        using var scope = new ObservationScope(hub);
        Observer.RecordOverload(error);
    }
}
