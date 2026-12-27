using Typeport.Duplex.Security;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientNoise
{
    private static readonly byte[] ClientIdentity = Enumerable.Repeat((byte)1, 32).ToArray();
    private static readonly byte[] ServerIdentity = Enumerable.Repeat((byte)2, 32).ToArray();

    private static bool IsEnabled => Environment.GetEnvironmentVariable("ENCRYPTION") == "noise";

    public static NoiseSecurity? CreateServer() =>
        Create(SecurityRole.Responder, ServerIdentity, ClientIdentity);

    public static NoiseSecurity? CreateClient() =>
        Create(SecurityRole.Initiator, ClientIdentity, ServerIdentity);

    private static NoiseSecurity? Create(SecurityRole role, byte[] identity, byte[] peerIdentity) =>
        IsEnabled
            ? new NoiseSecurity(
                role,
                identity,
                NoiseSecurity.CreatePinnedKeyVerifier(NoiseSecurity.DerivePublicKey(peerIdentity))
            )
            : null;
}
