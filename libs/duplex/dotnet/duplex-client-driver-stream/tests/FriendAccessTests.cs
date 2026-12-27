using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Client.Driver.Stream.Tests;

public class FriendAccessTests
{
    [Fact]
    public void should_use_only_public_core_contracts() =>
        CoreReferenceCheck.VerifyReferences(typeof(ClientStreamDriver).Assembly, []);
}
