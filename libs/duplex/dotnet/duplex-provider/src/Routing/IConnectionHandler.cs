#nullable enable
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IConnectionHandler
{
    ValueTask<HandshakeValidationOutcome> ValidateAsync(
        object? open,
        CancellationToken cancellation
    );
}
