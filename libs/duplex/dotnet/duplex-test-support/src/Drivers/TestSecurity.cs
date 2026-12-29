using Typeport.Duplex.Security;

namespace Typeport.Duplex.TestSupport.Drivers;

public static class TestSecurity
{
    public static byte[] UserIdentity => Enumerable.Repeat((byte)1, 32).ToArray();

    public static byte[] CalculatorIdentity => Enumerable.Repeat((byte)2, 32).ToArray();

    public static byte[] UntrustedIdentity => Enumerable.Repeat((byte)9, 32).ToArray();

    public static NoiseSecurity CreateClientNoise(bool signedBatches = true) =>
        new(
            SecurityRole.Initiator,
            UserIdentity,
            NoiseSecurity.CreatePinnedKeyVerifier(
                NoiseSecurity.DerivePublicKey(CalculatorIdentity)
            ),
            signedBatches
        );

    public static NoiseSecurity CreateUntrustedClientNoise(bool signedBatches = true) =>
        new(
            SecurityRole.Initiator,
            UntrustedIdentity,
            NoiseSecurity.CreatePinnedKeyVerifier(
                NoiseSecurity.DerivePublicKey(CalculatorIdentity)
            ),
            signedBatches
        );

    public static NoiseSecurity CreateProviderNoise(bool signedBatches = true) =>
        new(
            SecurityRole.Responder,
            CalculatorIdentity,
            NoiseSecurity.CreatePinnedKeyVerifier(NoiseSecurity.DerivePublicKey(UserIdentity)),
            signedBatches
        );
}
