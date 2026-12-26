#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Client;

internal static class InitRequest
{
    private const int IdLength = 4;

    public static HandshakeMessage Create(
        EndpointPreparation preparation,
        ProtocolDefinition protocol,
        object? payload
    )
    {
        var id = GetId(preparation.GetRandomBytes());
        var version = protocol.Version;
        try
        {
            return preparation.CreateOpen(
                id,
                EndpointRegistration.CoreVersion,
                version,
                protocol.GetVersion(version.Minor)?.Fingerprint ?? 0,
                payload
            );
        }
        catch (Exception error)
        {
            var exception = ChannelException.ConvertError(error);
            if (exception == error)
                throw;
            throw exception;
        }
    }

    private static uint GetId(byte[] random)
    {
        var start = random.Length - IdLength;
        return (uint)(
            random[start]
            | (random[start + 1] << 8)
            | (random[start + 2] << 16)
            | (random[start + 3] << 24)
        );
    }
}
