#nullable enable
namespace Typeport.Duplex.Integration;

public interface IDispatchWork
{
    void Dispatch();
}

public interface ICapacityWork : IDispatchWork
{
    /// <summary>
    /// Checked again after a capacity probe. A canceled operation must still dispatch its cleanup
    /// without waiting for a write or acting on a replacement operation.
    /// </summary>
    bool RequiresCapacity { get; }

    void Reject(ErrorCode reason);
}
