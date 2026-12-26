#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class HandshakeDecisions
{
    private readonly HandshakeType handshake;
    private readonly IConnectionHandler handler;

    public HandshakeDecisions(HandshakeType handshake, IConnectionHandler handler)
    {
        this.handshake = handshake;
        this.handler = handler;
    }

    public void Decide(AcceptanceCandidate candidate)
    {
        var attempt = candidate.Attempt;
        object? payload;
        try
        {
            payload = attempt.DecodeOpen();
        }
        catch (Exception) when (attempt.CanHandleFailure())
        {
            candidate.Settle(OpenOutcome.CreateFailure(ErrorCode.MalformedMessage));
            return;
        }
        if (!attempt.IsCurrent())
            return;
        OpeningDecision? result;
        try
        {
            var decision = handler.DecideAsync(
                handshake.Open == null ? default(Unit) : payload,
                candidate.Cancellation
            );
            if (!decision.IsCompleted)
            {
                decision
                    .AsTask()
                    .ContinueWith(
                        task =>
                        {
                            var outcome = Resolve(task);
                            attempt.TryPost(() => candidate.Settle(outcome));
                        },
                        CancellationToken.None,
                        TaskContinuationOptions.ExecuteSynchronously,
                        TaskScheduler.Default
                    );
                return;
            }
            result = decision.GetAwaiter().GetResult();
        }
        catch (Exception error) when (attempt.CanHandleFailure())
        {
            candidate.Settle(OpenOutcome.ConvertError(error));
            return;
        }
        candidate.Settle(Resolve(result));
    }

    private static OpenOutcome Resolve(Task<OpeningDecision> task)
    {
        try
        {
            return Resolve(task.GetAwaiter().GetResult());
        }
        catch (Exception error)
        {
            return OpenOutcome.ConvertError(error);
        }
    }

    private static OpenOutcome Resolve(OpeningDecision? result) =>
        result == null
            ? OpenOutcome.CreateFailure(ErrorCode.HandlerFailure)
            : new OpenOutcome(result.IsAccepted ? null : ErrorCode.Denial, result.Payload, true);
}
