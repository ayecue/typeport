#nullable enable
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public abstract class ProviderRouter : Router, IConnectionHandler
{
    public abstract ValueTask<HandshakeValidationOutcome> ValidateAsync(
        object? open,
        CancellationToken cancellation
    );
}
