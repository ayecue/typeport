#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>
/// Receives the facts of one channel on the hub's owner. Every method must be a bounded local update that neither
/// throws, runs application code nor uses the hub.
/// </summary>
public interface IChannelObserver
{
    void RecordSessionStart();

    void RecordSessionEnd();

    /// <summary>The health of the current session has changed. Each session starts healthy.</summary>
    void RecordHealth(Health health);

    /// <summary>A local operation failed with <see cref="ErrorCode.Overload"/>.</summary>
    /// <param name="rejection">
    /// Identifies the failure, which can pass through several operations and channels. Compare it by reference only and
    /// never retain it.
    /// </param>
    void RecordOverload(object rejection);

    void RecordInvalidNotification();

    /// <param name="isLocal">False if the peer closed the channel.</param>
    /// <param name="occupancy">From before the cleanup, which can still record further facts.</param>
    void BeginClose(ErrorCode reason, bool isLocal, in ChannelOccupancy occupancy);

    void FinishClose();
}
