using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests;

public class FriendAccessTests
{
    [Fact]
    public void should_use_only_public_core_contracts() =>
        CoreReferenceCheck.VerifyReferences(typeof(TcpServer).Assembly, []);
}
