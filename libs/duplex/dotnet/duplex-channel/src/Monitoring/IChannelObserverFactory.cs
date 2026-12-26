#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Creates separate state for each channel that shares the options.</summary>
public interface IChannelObserverFactory
{
    /// <param name="gauges">Unavailable until the channel's constructor returns.</param>
    IChannelObserver Create(GaugeAccess<ChannelOccupancy> gauges);
}
