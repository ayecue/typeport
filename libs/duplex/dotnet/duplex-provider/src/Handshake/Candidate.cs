#nullable enable
using System;
using System.Runtime.ExceptionServices;
using System.Threading;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class AcceptanceCandidate
{
    private readonly HandshakeAcceptance owner;
    private readonly VersionNegotiation versions;
    private readonly HandshakeMessage open;
    private readonly VersionInfo? info;

    // Handlers can still use their token after the attempt ends.
    private CancellationTokenSource? cancellation;
    private HandshakeMessage? reply;

    public AcceptanceCandidate(
        HandshakeAcceptance owner,
        VersionNegotiation versions,
        HandshakeInput input,
        VersionInfo? info
    )
    {
        this.owner = owner;
        this.versions = versions;
        open = input.Message;
        this.info = info;
        Attempt = input.Claim(Cancel);
    }

    public DecisionAttempt Attempt { get; }
    public CancellationToken Cancellation => (cancellation ??= new CancellationTokenSource()).Token;
    public HandshakeState HandshakeState { get; private set; } = HandshakeState.Validating;

    public void Settle(HandshakeOutcome outcome)
    {
        if (!Attempt.IsCurrent())
            return;
        try
        {
            reply = versions.Prepare(Attempt, open, info, outcome);
        }
        catch (Exception) when (Attempt.CanHandleFailure())
        {
            reply = versions.Prepare(
                Attempt,
                open,
                info,
                HandshakeOutcome.CreateFailure(ErrorCode.MalformedMessage)
            );
        }
        if (Attempt.IsCurrent())
            Attempt.Submit(Write);
    }

    private void Cancel()
    {
        owner.Cancel(this);
        try
        {
            cancellation?.Cancel();
        }
        catch (AggregateException error) when (error.InnerExceptions.Count == 1)
        {
            ExceptionDispatchInfo.Capture(error.InnerExceptions[0]).Throw();
        }
    }

    private ControlResult Write(ControlTransition turn)
    {
        try
        {
            var result = TryWrite(turn);
            if (result == ControlResult.Blocked)
                HandshakeState = HandshakeState.Processing;
            return result;
        }
        finally
        {
            if (Attempt.IsRevoked)
                owner.Release(this);
        }
    }

    private ControlResult TryWrite(ControlTransition turn)
    {
        if (reply!.Kind == FrameKind.Ack && reply.Connection == 0)
        {
            if (!turn.HasCapacity())
                return ControlResult.Blocked;
            var bytes = turn.GetRandomBytes();
            if (!turn.IsCurrent())
                return ControlResult.Stale;
            reply = turn.AssignConnection(reply, ConnectionIdentity.GetConnectionId(bytes));
            // Replay eligibility depends on the identity published by Channel, including inside the first flush.
            owner.PrepareReplay(reply);
        }
        return turn.TryCommit(reply);
    }
}
