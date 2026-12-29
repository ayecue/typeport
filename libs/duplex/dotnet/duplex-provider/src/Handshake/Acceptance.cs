#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class HandshakeAcceptance
{
    private readonly VersionNegotiation versions;
    private readonly HandshakeValidationHandler? decisions;
    private HashSet<uint>? refusalIds;
    private AcceptanceCandidate? pending;
    private HandshakeMessage? replay;

    public HandshakeAcceptance(VersionNegotiation versions, HandshakeValidationHandler? decisions)
    {
        this.versions = versions;
        this.decisions = decisions;
    }

    private AcceptanceCandidate? Current => pending?.Attempt.IsRevoked == false ? pending : null;
    public HandshakeState HandshakeState => Current?.HandshakeState ?? HandshakeState.Idle;

    public void Reset()
    {
        pending = null;
        replay = null;
        refusalIds = null;
    }

    public void Accept(HandshakeInput input)
    {
        var open = input.Message;
        if (Current?.Attempt.Id == open.Id || refusalIds?.Contains(open.Id) == true)
            return;
        if (versions.Check(open, out var info, out var path) is ErrorCode reason)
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
        var sessionMigration = versions.CreateSessionMigration(open, path);
        var candidate = new AcceptanceCandidate(this, versions, input, info, sessionMigration);
        pending = candidate;
        if (decisions == null)
            candidate.Settle(HandshakeOutcome.Acceptance);
        else
            decisions.Validate(candidate);
    }

    private void Refuse(HandshakeInput input, ErrorCode reason)
    {
        var id = input.Message.Id;
        var pendingIds = refusalIds ??= new HashSet<uint>();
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
