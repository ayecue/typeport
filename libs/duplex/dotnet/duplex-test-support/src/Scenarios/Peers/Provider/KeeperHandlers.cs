using Typeport.Duplex.TestSupport.Vault.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class KeeperScenarioRouter(ScenarioSettings settings) : KeeperRouter
{
    public override ValueTask<string> HandleReveal(
        Reveal message,
        IRequestContext<string> context
    ) =>
        settings.Handles("Reveal")
            ? new($"the {message.Name}")
            : base.HandleReveal(message, context);
}
