using Typeport.Duplex.Security;

namespace Typeport.Duplex.IO.WebSocket.Tests.Support;

internal static class ConnectionSetup
{
    public static readonly WebSocketAttachment ClientRole = new(DriverRoles.Client);
    public static readonly WebSocketAttachment ProviderRole = new(DriverRoles.Provider);

    public static NoiseSecurity CreateSecurity(SecurityRole role)
    {
        // Both peers have the same identity.
        var identity = Enumerable.Repeat((byte)1, 32).ToArray();
        return new NoiseSecurity(
            role,
            identity,
            NoiseSecurity.CreatePinnedKeyVerifier(NoiseSecurity.DerivePublicKey(identity))
        );
    }
}
