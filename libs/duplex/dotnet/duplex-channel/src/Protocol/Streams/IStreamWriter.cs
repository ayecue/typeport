#nullable enable
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IStreamWriter<TItem, TEnd>
{
    ValueTask WriteAsync(TItem item);

    ValueTask FinishAsync(TEnd end = default!);
}
