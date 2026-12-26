#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Diagnostics.Network;

public readonly struct TransportGauges
{
    internal TransportGauges(in TransportOccupancy occupancy, long? lastDriverBytes)
    {
        OrderedBytes = occupancy.OrderedBytes;
        StrategyBytes = occupancy.StrategyBytes;
        LastDriverBytes = lastDriverBytes;
        IsSubmissionPending = occupancy.IsSubmissionPending;
        IsWaitingForCapacity = occupancy.IsWaitingForCapacity;
        AreReadsPaused = occupancy.AreReadsPaused;
        ReadyMessages = occupancy.ReadyMessages;
        AttachedChannels = occupancy.AttachedChannels;
    }

    /// <summary>Encoded frames that the driver has not received yet.</summary>
    public long OrderedBytes { get; }

    /// <summary>Snapshots that delivery strategies have not selected yet.</summary>
    public long StrategyBytes { get; }

    /// <summary>
    /// The driver's queue when the transport last checked its capacity, or null before the first check. It can be out of
    /// date, so don't add it to the other gauges.
    /// </summary>
    public long? LastDriverBytes { get; }

    /// <summary>The driver has not finished the last submitted record. Null unless it tracks completion.</summary>
    public bool? IsSubmissionPending { get; }

    public bool IsWaitingForCapacity { get; }

    public bool AreReadsPaused { get; }

    public int ReadyMessages { get; }

    public int AttachedChannels { get; }
}
