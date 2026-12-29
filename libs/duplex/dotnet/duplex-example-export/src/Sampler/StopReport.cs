namespace Typeport.Duplex.Example.Export;

/// <summary>What a sampler had not exported when it stopped.</summary>
public sealed class StopReport
{
    internal StopReport(
        int omittedTransports,
        int omittedChannels,
        long unreadEvents,
        long skippedTicks,
        bool hasPendingBatch
    )
    {
        OmittedTransports = omittedTransports;
        OmittedChannels = omittedChannels;
        UnreadEvents = unreadEvents;
        SkippedTicks = skippedTicks;
        HasPendingBatch = hasPendingBatch;
    }

    /// <summary>Transports without a submitted final sample.</summary>
    public int OmittedTransports { get; }

    /// <summary>Channels without a submitted final sample.</summary>
    public int OmittedChannels { get; }

    public long UnreadEvents { get; }

    public long SkippedTicks { get; }

    /// <summary>The worker had not finished the last submitted batch yet.</summary>
    public bool HasPendingBatch { get; }
}
