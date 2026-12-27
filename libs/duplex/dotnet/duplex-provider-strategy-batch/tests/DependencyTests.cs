using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Provider.Strategy.Batch.Tests;

public class DependencyTests
{
    [Fact]
    public void should_reference_only_protocol_definitions_of_core() =>
        CoreReferenceCheck.VerifyDefinitions(
            typeof(ProviderBatchPolicy).Assembly,
            [
                "Typeport.Duplex.MessageType",
                "Typeport.Duplex.ProtocolDefinition",
                "Typeport.Duplex.VersionNumber",
            ]
        );
}
