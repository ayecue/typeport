#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ChannelLifecycle : ISessionView, IGaugeSource<ChannelOccupancy>
{
    private readonly Transport transport;
    private readonly EndpointDispatch dispatch;
    private readonly HealthMonitor health;
    private readonly ControlWriter controls;
    private readonly NotificationSender sender;
    private readonly CapacityRetry retry;
    private readonly FragmentReceiver fragments;
    private readonly ChannelEventSource events;
    private readonly FinalClose finalClose;
    private readonly SessionRetirement retirement;
    private EndpointPolicy policy = null!;
    private ActiveSession? active;

    public ChannelLifecycle(
        Transport transport,
        uint channel,
        Role role,
        HealthMonitor health,
        FrameOutput output,
        ControlWriter controls,
        NotificationSender sender,
        CapacityRetry retry,
        FragmentReceiver fragments,
        ChannelEventSource events,
        IChannelObserverFactory? observer
    )
    {
        this.transport = transport;
        dispatch = output.Route.Dispatch;
        this.health = health;
        this.controls = controls;
        this.sender = sender;
        this.retry = retry;
        this.fragments = fragments;
        this.events = events;
        Monitor = ChannelMonitor.Create(
            this,
            transport.Hub,
            channel,
            role,
            observer,
            ((IObservedTransport)transport).Events
        );
        finalClose = new FinalClose(this, transport, output, controls, retry, events);
        retirement = new SessionRetirement(this, output, controls, finalClose, events);
    }

    public ChannelMonitor? Monitor { get; }

    public long Generation { get; private set; }

    public ErrorCode? CloseReason { get; private set; }

    public ErrorCode? GetEndReason() => CloseReason ?? transport.EndReason ?? active?.PeerClose;

    public ActiveSession? GetSession() => active;

    public bool IsCurrent(ActiveSession session) =>
        active == session && session.PeerClose == null && transport.EndReason == null;

    ChannelOccupancy IGaugeSource<ChannelOccupancy>.ReadGauges(bool isDetailed) =>
        new ChannelOccupancy(
            GetHandshakeState(),
            sender.QueuedCount,
            sender.Store.CallCount,
            sender.Store.RequestCount,
            isDetailed ? sender.Store.CountStreamsAwaitingCredit() : null
        );

    public HandshakeState GetHandshakeState() =>
        active != null ? HandshakeState.Success : policy.Events.HandshakeState;

    public Health GetHealth() => health.GetHealth(active);

    public bool IsReleasing() => retirement.IsReleasing;

    public void VerifyOwner() => transport.Hub.VerifyOwner();

    public void ResumeDispatch() => dispatch.ResumeDispatch();

    public void Attach(EndpointPolicy policy) => this.policy = policy;

    public void AttachRelease(Action detach) => finalClose.Attach(detach);

    public void Detach() => policy.Events.Detach();

    public void ReportCoreMismatch(byte peerCore) =>
        (policy.Events as ICoreMismatchHandler)?.HandleCoreMismatch(peerCore);

    public void FinishClose() => finalClose.Send(null);

    public void Start()
    {
        health.Start(transport.Hub, RunHealthCheck);
        if (CloseReason != null)
        {
            health.Dispose();
            return;
        }
        // A synchronous Open can already have established and retired a session.
        if (Generation == 0 && policy.Attempt == null)
            policy.RunTurn(true);
    }

    public void HandleSessionEnd()
    {
        if (policy.IsIdle)
            policy.RunTurn(false);
    }

    public void Install(ActiveSession session)
    {
        // A client can still have a retry of its Open scheduled, which would displace the queue's.
        policy.Revoke();
        retirement.Reset();
        Generation++;
        health.Reset();
        active = session;
        session.Install(sender.Store);
        Monitor?.StartSession(session.Core, session.Protocol);
    }

    public void FinishAcceptance(ActiveSession session)
    {
        if (!IsCurrent(session))
            return;
        // A queued application codec can fail after the Ack has committed.
        var failure = new CallbackFailure();
        failure.Invoke(() => sender.DrainQueue(this, session));
        if (IsCurrent(session))
            failure.Invoke(() => new SessionActivation(this, session).Notify(policy.Events));
        failure.ThrowOnFailure();
    }

    public void RunHealthCheck()
    {
        if (GetEndReason() != null)
            return;
        var current = active;
        if (current == null)
        {
            policy.Events.HandleCheck();
            return;
        }
        if (!health.Check())
            return;
        if (health.HasTimedOut())
            EndSession(ErrorCode.Timeout, true);
        else
            controls.TryWrite(this, new Control(FrameKind.Ping), current.Connection);
        health.Report(active, events, Monitor);
    }

    public void RecordActivity()
    {
        if (health.RecordActivity())
            health.Report(active, events, Monitor);
    }

    public void HandleControl(Control control, uint connection)
    {
        if (CloseReason != null)
        {
            return;
        }
        var current = active;
        switch (control.Kind)
        {
            case FrameKind.Listen:
            case FrameKind.Open:
            case FrameKind.Ack:
            case FrameKind.Refuse:
                policy.Receive(control, connection);
                break;
            case var _ when current?.PeerClose != null:
                return;
            case FrameKind.Ping when current != null && connection == current.Connection:
                RecordActivity();
                if (IsCurrent(current))
                    controls.TryWrite(this, new Control(FrameKind.Pong), connection);
                break;
            case FrameKind.Pong when current != null && connection == current.Connection:
                RecordActivity();
                break;
            case FrameKind.Close when current != null && connection == current.Connection:
                if (current.PendingDeliveries == 0)
                    EndSession(control.Reason, false);
                else
                    DeferEnd(current, control.Reason);
                break;
        }
        health.Report(active, events, Monitor);
    }

    private void DeferEnd(ActiveSession session, ErrorCode reason)
    {
        session.PeerClose = reason;
        retry.Cancel();
        sender.ClearQueues();
        fragments.Clear();
        dispatch.Enqueue(() =>
        {
            if (active != session)
                return;
            EndSession(reason, false);
        });
        // Cancellation callbacks can deliver input or close the channel, so the end is already queued.
        session.Exchanges.Stop(reason);
        ResumeDispatch();
    }

    /// <param name="notifyRemote">False if the peer or the transport has ended the connection.</param>
    public void Close(ErrorCode reason, bool notifyRemote) =>
        Close(
            reason,
            notifyRemote ? active?.Connection ?? retirement.UnsentConnection : null,
            notifyRemote,
            // The end of the transport also closes its channels as if locally.
            isRequested: notifyRemote && transport.EndReason == null
        );

    /// <summary>Closes the channel, telling the peer on <paramref name="connection"/> even if it was never installed.</summary>
    public void CloseConnection(ErrorCode reason, uint connection) =>
        Close(reason, connection, true, isRequested: false);

    /// <param name="isRequested">False if a failure closes the channel.</param>
    private void Close(ErrorCode reason, uint? connection, bool isLocal, bool isRequested)
    {
        if (CloseReason != null)
        {
            finalClose.HandleTransportEnd();
            return;
        }
        CloseReason = reason;
        Monitor?.BeginClose(reason, GetHandshakeState(), isLocal, isRequested);
        health.Dispose();
        if (IsReleasing())
        {
            sender.Clear(reason);
            return;
        }
        var failure = new CallbackFailure();
        failure.Invoke(() => Retire(reason, false));
        failure.Invoke(() => finalClose.Send(connection));
        failure.ThrowOnFailure();
    }

    private void EndSession(ErrorCode reason, bool notifyRemote)
    {
        if (policy.Reopens)
            Retire(reason, notifyRemote);
        else
            Close(reason, notifyRemote);
    }

    private void Retire(ErrorCode reason, bool notifyRemote)
    {
        var session = active;
        Generation++;
        var attempt = policy.Attempt;
        active = null;
        if (session != null)
            Monitor?.EndSession(reason);
        policy.Revoke();
        sender.Clear(reason);
        fragments.Clear();
        ResumeDispatch();
        // This runs application code, so the attempt is already detached.
        attempt?.Cancel();
        if (session != null)
            retirement.Retire(session, reason, notifyRemote);
    }
}
