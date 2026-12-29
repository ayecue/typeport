using System.Collections.Generic;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IResponseWriter<TStart, TItem>
{
    ValueTask StartAsync(TStart start);

    ValueTask WriteAsync(TItem item);

    ValueTask WriteAllAsync(IEnumerable<TItem> items);
}
