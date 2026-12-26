#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Lets the package that created a recorder find it again.</summary>
public interface IObservedChannel
{
    IChannelObserver? Observer { get; }
}
