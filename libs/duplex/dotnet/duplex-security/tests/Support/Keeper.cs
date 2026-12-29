using Typeport.Duplex.TestSupport.Vault.Provider;

namespace Typeport.Duplex.Security.Tests.Support;

internal sealed class Keeper : KeeperRouter
{
    public override ValueTask<string> HandleReveal(
        Reveal message,
        IRequestContext<string> context
    ) => new(message.Name);
}
