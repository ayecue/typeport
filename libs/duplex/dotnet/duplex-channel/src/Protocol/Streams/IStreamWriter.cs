#nullable enable
using System.Collections.Generic;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IStreamWriter<TItem, TEnd>
{
    ValueTask WriteAsync(TItem item);

    ValueTask WriteAllAsync(IEnumerable<TItem> items);

    ValueTask FinishAsync(TEnd end = default!);
}
