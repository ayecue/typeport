#nullable enable
namespace Typeport.Duplex.Client.Strategy.Batch;

public readonly struct ClientBatchOptions
{
    public ClientBatchOptions(bool validates) => Validates = validates;

    /// <summary>Applies the declared limit of each message before it is sent.</summary>
    public bool Validates { get; }
}
