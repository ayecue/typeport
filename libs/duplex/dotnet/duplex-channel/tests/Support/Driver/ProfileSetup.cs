using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Driver;

public abstract class ProfileSetup
{
    private protected readonly Hub hub = new(() => 0);

    private protected sealed class HttpDriver : TestDriver
    {
        public override string Name => "http";
    }
}
