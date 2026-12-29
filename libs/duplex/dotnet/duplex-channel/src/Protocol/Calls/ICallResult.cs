#nullable enable
namespace Typeport.Duplex;

public interface ICallResult
{
    bool IsFailure { get; }

    object? Payload { get; }
}
