#nullable enable
namespace Typeport.Duplex.Integration;

public readonly struct TransportOccupancy
{
    public TransportOccupancy(
        long orderedBytes,
        long strategyBytes,
        bool? isSubmissionPending,
        bool isWaitingForCapacity,
        bool areReadsPaused,
        int readyMessages,
        int attachedChannels
    )
    {
        OrderedBytes = orderedBytes;
        StrategyBytes = strategyBytes;
        IsSubmissionPending = isSubmissionPending;
        IsWaitingForCapacity = isWaitingForCapacity;
        AreReadsPaused = areReadsPaused;
        ReadyMessages = readyMessages;
        AttachedChannels = attachedChannels;
    }

    /// <summary>Encoded frames that the driver has not received yet.</summary>
    public long OrderedBytes { get; }

    /// <summary>Snapshots that delivery strategies have not selected yet.</summary>
    public long StrategyBytes { get; }

    /// <summary>
    /// The driver has not finished the last submitted record. Also true while its write fails. Null unless the driver
    /// tracks completion.
    /// </summary>
    public bool? IsSubmissionPending { get; }

    public bool IsWaitingForCapacity { get; }

    public bool AreReadsPaused { get; }

    public int ReadyMessages { get; }

    public int AttachedChannels { get; }
}
