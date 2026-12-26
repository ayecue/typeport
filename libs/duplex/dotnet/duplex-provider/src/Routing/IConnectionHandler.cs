#nullable enable
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IConnectionHandler
{
    ValueTask<OpeningDecision> DecideAsync(object? open, CancellationToken cancellation);
}
