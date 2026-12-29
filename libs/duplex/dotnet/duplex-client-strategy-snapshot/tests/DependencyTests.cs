using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

public class DependencyTests
{
    [Fact]
    public void should_reference_only_protocol_definitions_of_core() =>
        CoreReferenceCheck.VerifyDefinitions(
            typeof(ClientSnapshotBinder).Assembly,
            [
                "Typeport.Duplex.Message",
                "Typeport.Duplex.MessageType",
                "Typeport.Duplex.ISnapshotMessage",
            ]
        );
}
