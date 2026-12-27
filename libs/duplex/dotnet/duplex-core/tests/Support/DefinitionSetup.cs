namespace Typeport.Duplex.Tests.Support;

internal static class DefinitionSetup
{
    internal static ProtocolDefinition CreateDefinition(
        VersionInfo[] versions,
        IReadOnlyList<IReadOnlyList<MessageType>> messages,
        Flavour[] flavours
    ) =>
        new(
            "Example",
            42u,
            new VersionNumber(1, 0),
            new VersionNumber(1, 0),
            versions,
            messages,
            null,
            flavours
        );
}
