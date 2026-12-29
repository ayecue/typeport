using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class TokenRouter : ServiceRouter
{
    public override ValueTask<HandshakeDecision<Session, Denial>> HandleHandshake(
        Credentials open,
        CancellationToken cancellation
    ) =>
        ValueTask.FromResult(
            open.Token == "t0k"
                ? HandshakeDecision<Session, Denial>.Accept(new Session($"hello, {open.User}"))
                : HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken)
        );
}
