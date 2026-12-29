#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

// The preconnection queue and the session it feeds share this store. Retirement
// replaces it before a cancellation callback can start a request for the next peer.
internal sealed class ExchangeStore
{
    private readonly Dictionary<uint, Inbound> requests = new();
    private readonly Dictionary<uint, Outbound> calls = new();
    private readonly HashSet<Inbound> draining = new();
    private readonly Stack<uint> available = new();
    private uint next;
    private int inputCount;
    private int activeResponseCount;
    private readonly HubShutdownRegistration registration;
    private int openCount;
    private bool isClosed;

    public ExchangeStore(
        NotificationSender sender,
        ChannelLifecycle lifecycle,
        Hub hub,
        ChannelSettings settings
    )
    {
        Sender = sender;
        Lifecycle = lifecycle;
        Hub = hub;
        Settings = settings;
        Deadlines = new DeadlineSchedule(hub);
        Writes = new WriteQueue(this);
        registration = new HubShutdownRegistration(hub, CloseOnShutdown);
    }

    public NotificationSender Sender { get; }
    public ChannelLifecycle Lifecycle { get; }
    public Hub Hub { get; }
    public ChannelSettings Settings { get; }
    public DeadlineSchedule Deadlines { get; }
    public WriteQueue Writes { get; }
    public ActiveSession? Session { get; private set; }
    public bool IsClosed => isClosed || registration.IsClosed;
    public bool IsWritable =>
        !IsClosed
        && Session != null
        && Lifecycle.IsCurrent(Session)
        && Lifecycle.GetEndReason() == null;

    /// <summary>Includes a canceled call until the peer has ended it, because its ID stays reserved.</summary>
    public int CallCount => calls.Count;
    public int RequestCount => requests.Count;

    public int CountStreamsAwaitingCredit()
    {
        var count = 0;
        foreach (var call in calls.Values)
            if (call.IsWaitingForCredit)
                count++;
        foreach (var request in requests.Values)
            if (request.IsWaitingForCredit)
                count++;
        return count;
    }

    public void Install(ActiveSession session) => Session = session;

    public uint Reserve(Outbound call)
    {
        if (calls.Count >= Settings.MaxPending)
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        var id = available.Count == 0 ? next++ : available.Pop();
        calls.Add(id, call);
        Register(call);
        return id;
    }

    public Outbound? FindCall(uint id) =>
        calls.TryGetValue(id, out var call) && call.IsCommitted ? call : null;

    public void Remove(Outbound call)
    {
        if (calls.TryGetValue(call.Id, out var current) && current == call)
        {
            calls.Remove(call.Id);
            available.Push(call.Id);
        }
    }

    public bool TryReserveInput()
    {
        if (inputCount >= Settings.MaxIncoming)
            return false;
        inputCount++;
        return true;
    }

    public void ReleaseInput() => inputCount--;

    public void Add(Inbound request)
    {
        requests.Add(request.Id, request);
        Register(request);
    }

    private void Register(ExchangeEntry entry)
    {
        entry.IsRegistered = true;
        IncrementOpenCount();
    }

    public void Unregister(ExchangeEntry entry)
    {
        if (!entry.IsRegistered)
            return;
        entry.IsRegistered = false;
        DecrementOpenCount();
    }

    /// <summary>Retains an ended request, whose ID is free again, so that a close can still settle its reader.</summary>
    public void AddDraining(Inbound request)
    {
        if (draining.Add(request))
            IncrementOpenCount();
    }

    public void RemoveDraining(Inbound request)
    {
        if (draining.Remove(request))
            DecrementOpenCount();
    }

    // The hub must not retain an abandoned channel once its last exchange ends.
    private void IncrementOpenCount()
    {
        if (openCount++ == 0)
            registration.TryRegister();
    }

    private void DecrementOpenCount()
    {
        if (--openCount == 0)
            registration.Unregister();
    }

    private void CloseOnShutdown() => Close(Lifecycle.GetEndReason() ?? ErrorCode.ClosedChannel);

    public Inbound? FindRequest(uint id) =>
        requests.TryGetValue(id, out var request) ? request : null;

    public bool TryStart()
    {
        if (activeResponseCount >= Settings.MaxActive)
            return false;
        activeResponseCount++;
        return true;
    }

    public void Remove(Inbound request)
    {
        if (FindRequest(request.Id) != request)
            return;
        requests.Remove(request.Id);
        if (request.IsResponding)
            activeResponseCount--;
    }

    /// <summary>Ends every request of the peer and fails blocked writes. Calls can still settle.</summary>
    public void Stop(ErrorCode reason)
    {
        Deadlines.Clear();
        var error = ChannelException.CreateChannelEnd(reason);
        foreach (var call in calls.Values)
            call.StopWriter(error);
        // A cancellation callback can close the store, which ends the remaining requests itself.
        foreach (var request in new List<Inbound>(requests.Values))
            request.Close(error);
        requests.Clear();
    }

    public void Close(ErrorCode reason)
    {
        // A cancellation callback can end the channel while the hub closes its exchanges.
        if (isClosed)
            return;
        isClosed = true;
        Deadlines.Clear();
        var error = ChannelException.CreateChannelEnd(reason);
        // Detach entries before cancellation callbacks can reenter the session.
        var openCalls = new List<Outbound>(calls.Values);
        var openRequests = new List<Inbound>(requests.Values);
        calls.Clear();
        requests.Clear();
        foreach (var call in openCalls)
            call.Close(error);
        foreach (var request in openRequests)
            request.Close(error);
        foreach (var request in new List<Inbound>(draining))
            request.FinishDraining();
    }
}
