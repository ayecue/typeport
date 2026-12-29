using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class ServiceHandlers(ScenarioSettings settings) : ServiceRouter
{
    public override ValueTask<HandshakeDecision<Session, Denial>> HandleHandshake(
        Credentials open,
        CancellationToken cancellation
    ) => settings.Handles("Open") ? new(Validate(open)) : base.HandleHandshake(open, cancellation);

    public override ValueTask<string> HandleWhoami(
        Whoami message,
        IRequestContext<string> context
    ) => settings.Handles("Whoami") ? new("ada") : base.HandleWhoami(message, context);

    private static HandshakeDecision<Session, Denial> Validate(Credentials open) =>
        (open.User, open.Token) switch
        {
            ("ada", "t0k") => HandshakeDecision<Session, Denial>.Accept(
                new Session($"hello, {open.User}")
            ),
            ("ada", _) => HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken),
            _ => HandshakeDecision<Session, Denial>.Refuse(Denial.UnknownUser),
        };
}
