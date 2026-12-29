using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Provider.Strategy.Snapshot.Tests;

public class DependencyTests
{
    [Fact]
    public void should_reference_only_protocol_definitions_of_core() =>
        CoreReferenceCheck.VerifyDefinitions(
            typeof(ProviderSnapshotBinder).Assembly,
            [
                "Typeport.Duplex.Message",
                "Typeport.Duplex.MessageType",
                "Typeport.Duplex.ISnapshotMessage",
            ]
        );
}
