#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Creates separate state for each transport that shares the options.</summary>
public interface IEventSinkFactory
{
    IEventSink Create(OwnerAccess owner);
}
