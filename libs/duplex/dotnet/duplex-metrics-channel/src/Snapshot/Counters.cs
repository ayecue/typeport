#nullable enable
using Typeport.Duplex.Internal.Diagnostics.Channel;

namespace Typeport.Duplex.Diagnostics.Channel;

/// <summary>Totals across the channel's sessions. Each stops at <see cref="long.MaxValue"/>.</summary>
public struct ChannelCounters
{
    private long sessionsStarted;
    private long sessionsEnded;
    private long overloadReturns;
    private long overloadCloses;
    private long invalidNotifications;

    /// <summary>Also identifies the current session, because connection numbers can repeat.</summary>
    public readonly long SessionsStarted => sessionsStarted;

    public readonly long SessionsEnded => sessionsEnded;

    /// <summary>
    /// Sends, snapshot submissions, requests and stream writes that failed locally with <see cref="ErrorCode.Overload"/>. Excludes the
    /// peer's rejections.
    /// </summary>
    public readonly long OverloadReturns => overloadReturns;

    /// <summary>Excludes a close or refusal by the peer.</summary>
    public readonly long OverloadCloses => overloadCloses;

    /// <summary>Notifications of the current session that could not be decoded or violated a requirement.</summary>
    public readonly long InvalidNotifications => invalidNotifications;

    /// <summary>At least one total has reached its maximum, so no rate can be derived from it.</summary>
    public readonly bool IsSaturated =>
        sessionsStarted == Counter.Limit
        || sessionsEnded == Counter.Limit
        || overloadReturns == Counter.Limit
        || overloadCloses == Counter.Limit
        || invalidNotifications == Counter.Limit;

    internal void AddSessionStart() => Counter.Add(ref sessionsStarted);

    internal void AddSessionEnd() => Counter.Add(ref sessionsEnded);

    internal void AddOverloadReturn() => Counter.Add(ref overloadReturns);

    internal void AddOverloadClose() => Counter.Add(ref overloadCloses);

    internal void AddInvalidNotification() => Counter.Add(ref invalidNotifications);
}
