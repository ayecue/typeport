using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

public class DependencyTests
{
    [Fact]
    public void should_reference_only_protocol_definitions_of_core() =>
        CoreReferenceCheck.VerifyDefinitions(
            typeof(ClientBatchPolicy).Assembly,
            [
                "Typeport.Duplex.MessageType",
                "Typeport.Duplex.ProtocolDefinition",
                "Typeport.Duplex.VersionNumber",
            ]
        );
}
