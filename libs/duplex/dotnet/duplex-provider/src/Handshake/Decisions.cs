#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class HandshakeValidationHandler
{
    private readonly HandshakeType handshake;
    private readonly IConnectionHandler handler;

    public HandshakeValidationHandler(HandshakeType handshake, IConnectionHandler handler)
    {
        this.handshake = handshake;
        this.handler = handler;
    }

    public void Validate(AcceptanceCandidate candidate)
    {
        var attempt = candidate.Attempt;
        object? payload;
        try
        {
            payload = attempt.DecodeOpen(candidate.SessionMigration);
        }
        catch (Exception) when (attempt.CanHandleFailure())
        {
            candidate.Settle(HandshakeOutcome.CreateFailure(ErrorCode.MalformedMessage));
            return;
        }
        if (!attempt.IsCurrent())
            return;
        HandshakeValidationOutcome? result;
        try
        {
            var decision = handler.ValidateAsync(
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
            candidate.Settle(HandshakeOutcome.ConvertError(error));
            return;
        }
        candidate.Settle(Resolve(result));
    }

    private static HandshakeOutcome Resolve(Task<HandshakeValidationOutcome> task)
    {
        try
        {
            return Resolve(task.GetAwaiter().GetResult());
        }
        catch (Exception error)
        {
            return HandshakeOutcome.ConvertError(error);
        }
    }

    private static HandshakeOutcome Resolve(HandshakeValidationOutcome? result) =>
        result == null
            ? HandshakeOutcome.CreateFailure(ErrorCode.HandlerFailure)
            : new HandshakeOutcome(
                result.IsAccepted ? null : ErrorCode.Denial,
                result.Payload,
                true
            );
}
