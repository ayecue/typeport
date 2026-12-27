using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class DecisionRouter : ServiceRouter
{
    public required Func<
        Credentials,
        CancellationToken,
        ValueTask<HandshakeDecision<Session, Denial>>
    > OnHandshake { get; init; }

    public int OpenCount { get; private set; }

    public override ValueTask<HandshakeDecision<Session, Denial>> HandleHandshake(
        Credentials open,
        CancellationToken cancellation
    )
    {
        OpenCount++;
        return OnHandshake(open, cancellation);
    }
}
