#nullable enable
using System;

namespace Typeport.Duplex.Internal.Protocol;

internal static class SupportedCore
{
    public static readonly VersionNumber Version = new VersionNumber(2, 0);

    public static void Check(ProtocolDefinition protocol)
    {
        if (protocol.Core.Major != Version.Major || protocol.Core.Minor > Version.Minor)
        {
            throw new ArgumentException(
                $"\"{protocol.Channel}\" builds on the core {protocol.Core}, which this duplex-core doesn't support"
            );
        }
    }
}
