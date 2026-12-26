using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class TokenRouter : ServiceRouter
{
    public override ValueTask<OpenDecision<Session, Denial>> HandleOpen(
        Credentials open,
        CancellationToken cancellation
    ) =>
        ValueTask.FromResult(
            open.Token == "t0k"
                ? OpenDecision<Session, Denial>.Accept(new Session($"hello, {open.User}"))
                : OpenDecision<Session, Denial>.Refuse(Denial.WrongToken)
        );
}
