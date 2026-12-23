using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Security.Tests.Support;

internal static class SecuritySetup
{
    internal const byte Core = 1;

    internal static readonly byte[] ClientIdentity = CreateIdentity(1);
    internal static readonly byte[] ProviderIdentity = CreateIdentity(2);

    internal static byte[] CreateIdentity(byte value) => Enumerable.Repeat(value, 32).ToArray();

    internal static byte[] LoadFixture(string name) =>
        TestFrames.DecodeHex(FixtureSetup.Fixtures[name]);

    internal static NoiseSecurity CreateClient(bool signsBatches = false) =>
        Create(SecurityRole.Initiator, ClientIdentity, ProviderIdentity, signsBatches);

    internal static NoiseSecurity CreateProvider(bool signsBatches = false) =>
        Create(SecurityRole.Responder, ProviderIdentity, ClientIdentity, signsBatches);

    internal static NoiseSecurity UseZeroFixtureKeys(NoiseSecurity security)
    {
        security.FillRandomBytes = Array.Clear;
        return security;
    }

    internal static byte[] Receive(ISecureSession session, byte[] received)
    {
        Assert.True(session.TryReceive(received, out var batch, out var reply));
        return batch ?? reply ?? [];
    }

    internal static (ISecureSession Client, ISecureSession Provider) CompleteHandshake(
        NoiseSecurity clientSecurity,
        NoiseSecurity providerSecurity
    )
    {
        var client = clientSecurity.CreateSession(Core);
        var provider = providerSecurity.CreateSession(Core);
        Receive(provider, Receive(client, Receive(provider, client.StartHandshake()!)));
        return (client, provider);
    }

    internal static byte[] Tamper(byte[] bytes, int index)
    {
        var copy = (byte[])bytes.Clone();
        // A slice count of 0 would mark the batch as a handshake, which is ignored.
        copy[index] ^= 0x40;
        return copy;
    }

    private static NoiseSecurity Create(
        SecurityRole role,
        byte[] identity,
        byte[] trustedIdentity,
        bool signsBatches
    ) =>
        new(
            role,
            identity,
            NoiseSecurity.CreatePinnedKeyVerifier(NoiseSecurity.DerivePublicKey(trustedIdentity)),
            signsBatches
        );
}
