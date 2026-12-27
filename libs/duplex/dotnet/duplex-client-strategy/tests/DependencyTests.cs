using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Client.Strategy.Tests;

public class DependencyTests
{
    [Fact]
    public void should_reference_only_protocol_definitions_of_core() =>
        CoreReferenceCheck.VerifyDefinitions(
            typeof(ClientSession).Assembly,
            [
                "Typeport.Duplex.Message",
                "Typeport.Duplex.MessageType",
                "Typeport.Duplex.ProtocolDefinition",
                "Typeport.Duplex.Role",
                "Typeport.Duplex.VersionNumber",
                "Typeport.Duplex.ISnapshotMessage",
            ]
        );
}
