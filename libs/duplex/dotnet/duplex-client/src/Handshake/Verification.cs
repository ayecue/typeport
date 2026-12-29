#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Client;

internal sealed class AckVerification
{
    private readonly ProtocolDefinition protocol;

    public AckVerification(ProtocolDefinition protocol)
    {
        this.protocol = protocol;
    }

    /// <summary>Returns why the client can't use the acknowledged connection, or null.</summary>
    public ErrorCode? Verify(HandshakeInput input, out object? payload)
    {
        var ack = input.Message;
        payload = null;
        if (
            !IsWithin(ack.Core, EndpointRegistration.CoreVersion)
            || !IsWithin(ack.Protocol, protocol.Version)
            || protocol.GetVersion(ack.Protocol.Minor)?.Fingerprint != ack.Fingerprint
        )
            return ErrorCode.VersionMismatch;
        if (protocol.Handshake == null)
            return null;
        try
        {
            payload = input.DecodeReply();
            return null;
        }
        catch (Exception) when (input.CanHandleFailure())
        {
            return ErrorCode.MalformedMessage;
        }
    }

    private static bool IsWithin(VersionNumber version, VersionNumber newest) =>
        version.Major == newest.Major && version.Minor <= newest.Minor;
}
