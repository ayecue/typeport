using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class ServiceHandlers(ScenarioSettings settings) : ServiceRouter
{
    public override ValueTask<OpenDecision<Session, Denial>> HandleOpen(
        Credentials open,
        CancellationToken cancellation
    ) => settings.Handles("Open") ? new(Decide(open)) : base.HandleOpen(open, cancellation);

    public override ValueTask<string> HandleWhoami(
        Whoami message,
        IRequestContext<string> context
    ) => settings.Handles("Whoami") ? new("ada") : base.HandleWhoami(message, context);

    private static OpenDecision<Session, Denial> Decide(Credentials open) =>
        (open.User, open.Token) switch
        {
            ("ada", "t0k") => OpenDecision<Session, Denial>.Accept(
                new Session($"hello, {open.User}")
            ),
            ("ada", _) => OpenDecision<Session, Denial>.Refuse(Denial.WrongToken),
            _ => OpenDecision<Session, Denial>.Refuse(Denial.UnknownUser),
        };
}
