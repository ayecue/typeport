using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Client.Driver.Stream.Tests.Support;

// A newer client sends the fingerprint of its newest minor. Only the Ack can
// reveal a disagreement about the older layout selected by the provider.
internal sealed class NextMinorChannel(Transport transport, bool compatible)
    : ClientChannel(
        transport,
        FixtureSetup.CopyBinding(CreateDefinition(compatible), Calculation.Binding),
        new UserRouter(),
        null,
        null
    )
{
    private static ProtocolDefinition CreateDefinition(bool compatible)
    {
        var current = Calculation.Definition;
        var version = current.Version;
        var versions = current.Versions.ToList();
        if (!compatible)
            versions[version.Minor] = new VersionInfo(
                versions[version.Minor].Fingerprint ^ 1,
                null,
                false
            );
        versions.Add(new VersionInfo(0, null, false));
        return new ProtocolDefinition(
            current.Channel,
            current.ChannelId,
            new VersionNumber(version.Major, (ushort)(version.Minor + 1)),
            current.Core,
            versions.ToArray(),
            current.Messages.ToArray(),
            current.Security,
            current.Flavours.Values.ToArray(),
            requiredCapabilities: current.RequiredCapabilities
        );
    }
}
