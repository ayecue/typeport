using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public class FriendAccessTests
{
    [Fact]
    public void should_use_only_public_integration_contracts() =>
        CoreReferenceCheck.VerifyReferences(typeof(ProviderChannel).Assembly, []);
}
