#nullable enable
namespace Typeport.Duplex.Strategy;

/// <summary>
/// Creates a per-transport ordered delivery strategy instance.
/// </summary>
public interface IOrderedStrategyFactory
{
    IOrderedStrategy Create();
}
