#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class OpenAcceptance
{
    private readonly VersionNegotiation versions;
    private readonly HandshakeDecisions? decisions;
    private HashSet<uint>? refusing;
    private AcceptanceCandidate? pending;
    private HandshakeMessage? replay;

    public OpenAcceptance(VersionNegotiation versions, HandshakeDecisions? decisions)
    {
        this.versions = versions;
        this.decisions = decisions;
    }

    private AcceptanceCandidate? Current => pending?.Attempt.IsRevoked == false ? pending : null;
    public OpeningState OpeningState => Current?.OpeningState ?? OpeningState.Listening;

    public void Reset()
    {
        pending = null;
        replay = null;
        refusing = null;
    }

    public void Accept(HandshakeInput input)
    {
        var open = input.Message;
        if (Current?.Attempt.Id == open.Id || refusing?.Contains(open.Id) == true)
            return;
        if (versions.Check(open, out var info) is ErrorCode reason)
        {
            Refuse(input, reason);
            return;
        }
        if (input.IsActive)
        {
            if (replay != null && replay.Id == open.Id)
                input.TryReplay(replay);
            else
                Refuse(input, ErrorCode.Busy);
            return;
        }
        if (Current != null)
            return;
        var candidate = new AcceptanceCandidate(this, versions, input, info);
        pending = candidate;
        if (decisions == null)
            candidate.Settle(OpenOutcome.Acceptance);
        else
            decisions.Decide(candidate);
    }

    private void Refuse(HandshakeInput input, ErrorCode reason)
    {
        var id = input.Message.Id;
        var pendingIds = refusing ??= new HashSet<uint>();
        pendingIds.Add(id);
        try
        {
            input.TryRefuse(versions.CreateRefusal(reason));
        }
        finally
        {
            pendingIds.Remove(id);
        }
    }

    public void PrepareReplay(HandshakeMessage reply) => replay = reply;

    public void Cancel(AcceptanceCandidate candidate)
    {
        if (pending != candidate)
            return;
        pending = null;
        replay = null;
    }

    public void Release(AcceptanceCandidate candidate)
    {
        if (pending == candidate)
            pending = null;
    }
}
