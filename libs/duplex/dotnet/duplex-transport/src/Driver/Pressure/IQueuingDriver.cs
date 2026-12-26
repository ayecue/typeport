#nullable enable
namespace Typeport.Duplex;

public interface IQueuingDriver : IDriver
{
    /// <summary>Counts toward the limit on bytes awaiting transmission.</summary>
    long QueuedBytes { get; }
}
