using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class DecisionRouter : ServiceRouter
{
    public required Func<
        Credentials,
        CancellationToken,
        ValueTask<OpenDecision<Session, Denial>>
    > OnOpen { get; init; }

    public int OpenCount { get; private set; }

    public override ValueTask<OpenDecision<Session, Denial>> HandleOpen(
        Credentials open,
        CancellationToken cancellation
    )
    {
        OpenCount++;
        return OnOpen(open, cancellation);
    }
}
