#nullable enable
using System;
using System.Linq;
using System.Security.Cryptography;
using Org.BouncyCastle.Math.EC.Rfc8032;

namespace Typeport.Duplex.Security;

/// <summary>
/// Implements <c>Noise_XX_25519_ChaChaPoly_SHA256</c>, compatible with the Rust and TypeScript cores.
/// Without a verifier, any peer is accepted.
/// </summary>
public sealed class NoiseSecurity : ITransportSecurity, IBatchOverhead
{
    private readonly byte[]? identity;
    private readonly byte[]? publicKey;
    private readonly Func<byte[], bool>? verify;

    /// <param name="identity">The 32-byte Ed25519 secret that proves this side's identity.</param>
    /// <param name="verify">Decides whether to trust the peer's Ed25519 public key. A peer without an identity is refused.</param>
    /// <param name="signsBatches">Signs each batch with the identity. Both peers must enable it.</param>
    public NoiseSecurity(
        SecurityRole role,
        byte[]? identity = null,
        Func<byte[], bool>? verify = null,
        bool signsBatches = false
    )
    {
        if (signsBatches && identity == null)
        {
            throw new ArgumentException("signing batches needs an identity", nameof(identity));
        }
        Role = role;
        this.identity = (byte[]?)identity?.Clone();
        publicKey = identity == null ? null : DerivePublicKey(identity);
        this.verify = verify;
        SignsBatches = signsBatches;
    }

    public SecurityRole Role { get; }

    public SecurityLevel Level =>
        verify == null ? SecurityLevel.Encryption : SecurityLevel.Authentication;

    public bool SignsBatches { get; }

    public int BatchOverhead => Noise.TagLength + (SignsBatches ? Ed25519.SignatureSize : 0);

    internal byte[]? PublicKey => publicKey;

    /// <summary>Overridden in tests for reproducible handshakes.</summary>
    internal Action<byte[]> FillRandomBytes { get; set; } =
        bytes => RandomNumberGenerator.Fill(bytes);

    public static Func<byte[], bool> CreatePinnedKeyVerifier(params byte[][] keys)
    {
        var pinnedKeys = keys.Select(key => (byte[])key.Clone()).ToArray();
        return publicKey => pinnedKeys.Any(key => key.AsSpan().SequenceEqual(publicKey));
    }

    public static byte[] DerivePublicKey(byte[] identity)
    {
        if (identity.Length != Ed25519.SecretKeySize)
        {
            throw new ArgumentException(
                $"an identity has {Ed25519.SecretKeySize} bytes, not {identity.Length}",
                nameof(identity)
            );
        }
        var publicKey = new byte[Ed25519.PublicKeySize];
        Ed25519.GeneratePublicKey(identity, 0, publicKey, 0);
        return publicKey;
    }

    public ISecureSession CreateSession(byte core) => new SecureSession(this, core);

    internal bool Trusts(byte[]? remote) => verify == null || (remote != null && verify(remote));

    internal byte[] Sign(byte[] message)
    {
        var signature = new byte[Ed25519.SignatureSize];
        Ed25519.Sign(identity, 0, publicKey, 0, message, 0, message.Length, signature, 0);
        return signature;
    }

    internal void SignInto(
        byte[] message,
        int messageLength,
        byte[] destination,
        int destinationOffset
    )
    {
        Ed25519.Sign(
            identity,
            0,
            publicKey,
            0,
            message,
            0,
            messageLength,
            destination,
            destinationOffset
        );
    }
}
