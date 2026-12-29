#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Client;

/// <summary>Repeats the <c>Open</c> of an attempt, with at most one waiting for capacity.</summary>
internal sealed class HandshakeRetry
{
    private readonly HandshakeAttempt attempt;
    private readonly HealthCheck? health;
    private uint missedChecks;
    private bool isSending;
    private bool hasRepeat;

    public HandshakeRetry(HandshakeAttempt attempt, HealthCheck? health)
    {
        this.attempt = attempt;
        this.health = health;
    }

    public uint Id => attempt.Id;
    public bool IsWaiting { get; private set; }

    public void Send()
    {
        // A synchronous peer can listen during submission. A scheduled repeat bounds the recursion.
        if (isSending)
        {
            hasRepeat = true;
            return;
        }
        isSending = true;
        hasRepeat = false;
        IsWaiting = false;
        try
        {
            attempt.TryWrite();
        }
        finally
        {
            isSending = false;
            if ((!attempt.IsCommitted || hasRepeat) && attempt.IsCurrent())
            {
                IsWaiting = true;
                attempt.WaitForOutput(Send);
            }
        }
    }

    public void Check()
    {
        if (health == null || !attempt.IsCurrent())
            return;
        if (++missedChecks > health.CloseThreshold)
            attempt.End(ErrorCode.Timeout);
        else
            Send();
    }
}
