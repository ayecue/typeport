using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IStreamReader<TItem, TResult>
{
    /// <summary>
    /// Reads earlier items before reporting a peer error. A declared failure settles Result and ends the items.
    /// Local cancellation discards unread items.
    /// </summary>
    ValueTask<StreamItem<TItem>> ReadAsync();

    Task<TResult> Result { get; }
}
