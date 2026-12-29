#nullable enable
using System;
using System.Buffers.Binary;
using System.Security.Cryptography;
using System.Text;
using Org.BouncyCastle.Math.EC.Rfc7748;
#if !NET8_0_OR_GREATER
using Org.BouncyCastle.Crypto;
using Org.BouncyCastle.Crypto.Parameters;
using BouncyChaCha20Poly1305 = Org.BouncyCastle.Crypto.Modes.ChaCha20Poly1305;
#endif

namespace Typeport.Duplex.Security;

internal static class Noise
{
    public const int KeyLength = 32;
    public const int TagLength = 16;
}

internal sealed class KeyPair
{
    private readonly byte[] secret;

    public KeyPair(byte[] secret)
    {
        this.secret = secret;
        PublicKey = new byte[Noise.KeyLength];
        X25519.ScalarMultBase(secret, 0, PublicKey, 0);
    }

    public byte[] PublicKey { get; }

    /// <summary>Returns null for a low-order public key, whose shared secret is predictable.</summary>
    public byte[]? ComputeSharedSecret(byte[] publicKey)
    {
        var agreement = new byte[Noise.KeyLength];
        return X25519.CalculateAgreement(secret, 0, publicKey, 0, agreement, 0) ? agreement : null;
    }
}

internal sealed class CipherState
{
    private const int NonceLength = 12;
    private const int CounterOffset = 4;

#if NET8_0_OR_GREATER
    private readonly System.Security.Cryptography.ChaCha20Poly1305 cipher;
#else
    private readonly BouncyChaCha20Poly1305 cipher = new BouncyChaCha20Poly1305();
    private readonly KeyParameter key;
    private readonly byte[] nonce = new byte[NonceLength];
#endif
    private ulong counter;

    public CipherState(byte[] key)
    {
#if NET8_0_OR_GREATER
        cipher = new System.Security.Cryptography.ChaCha20Poly1305(key);
#else
        this.key = new KeyParameter(key);
#endif
    }

    /// <summary><paramref name="output"/> receives the ciphertext followed by its tag.</summary>
    public void Encrypt(
        ReadOnlySpan<byte> associatedData,
        ReadOnlySpan<byte> plaintext,
        Span<byte> output
    )
    {
#if NET8_0_OR_GREATER
        Span<byte> nonce = stackalloc byte[NonceLength];
        nonce.Slice(0, CounterOffset).Clear();
        BinaryPrimitives.WriteUInt64LittleEndian(nonce.Slice(CounterOffset), counter);
        cipher.Encrypt(
            nonce,
            plaintext,
            output.Slice(0, plaintext.Length),
            output.Slice(plaintext.Length, Noise.TagLength),
            associatedData
        );
        counter++;
#else
        InitializeCipher(true, associatedData.ToArray());
        var plainArray = plaintext.ToArray();
        var outArray = new byte[plaintext.Length + Noise.TagLength];
        var length = cipher.ProcessBytes(plainArray, 0, plainArray.Length, outArray, 0);
        cipher.DoFinal(outArray, length);
        outArray.CopyTo(output);
        counter++;
#endif
    }

    /// <summary>Returns false on failed authentication, after which <paramref name="output"/> must not be used.</summary>
    public bool TryDecrypt(
        ReadOnlySpan<byte> associatedData,
        ReadOnlySpan<byte> ciphertext,
        Span<byte> output
    )
    {
        if (ciphertext.Length < Noise.TagLength)
        {
            return false;
        }
        var payloadLength = ciphertext.Length - Noise.TagLength;
#if NET8_0_OR_GREATER
        Span<byte> nonce = stackalloc byte[NonceLength];
        nonce.Slice(0, CounterOffset).Clear();
        BinaryPrimitives.WriteUInt64LittleEndian(nonce.Slice(CounterOffset), counter);
        try
        {
            cipher.Decrypt(
                nonce,
                ciphertext.Slice(0, payloadLength),
                ciphertext.Slice(payloadLength, Noise.TagLength),
                output.Slice(0, payloadLength),
                associatedData
            );
        }
        catch (CryptographicException)
        {
            return false;
        }
        counter++;
        return true;
#else
        InitializeCipher(false, associatedData.ToArray());
        var cipherArray = ciphertext.ToArray();
        var outArray = new byte[payloadLength];
        var length = cipher.ProcessBytes(cipherArray, 0, cipherArray.Length, outArray, 0);
        try
        {
            cipher.DoFinal(outArray, length);
        }
        catch (InvalidCipherTextException)
        {
            return false;
        }
        outArray.CopyTo(output);
        counter++;
        return true;
#endif
    }

#if !NET8_0_OR_GREATER
    private void InitializeCipher(bool encrypts, byte[] associatedData)
    {
        Array.Clear(nonce, 0, CounterOffset);
        BinaryPrimitives.WriteUInt64LittleEndian(nonce.AsSpan(CounterOffset), counter);
        cipher.Init(encrypts, new AeadParameters(key, Noise.TagLength * 8, nonce, associatedData));
    }
#endif
}

internal sealed class SymmetricState
{
    private static readonly byte[] ProtocolName = Encoding.ASCII.GetBytes(
        "Noise_XX_25519_ChaChaPoly_SHA256"
    );

    private byte[] chainKey = ProtocolName;
    private CipherState? cipher;

    public SymmetricState(byte[] prologue)
    {
        Hash = ProtocolName;
        MixHash(prologue);
    }

    public byte[] Hash { get; private set; }

    public void MixHash(byte[] data)
    {
        using var hasher = SHA256.Create();
        Hash = hasher.ComputeHash(Bytes.Concat(Hash, data));
    }

    public void MixKey(byte[] input)
    {
        var (nextChainKey, key) = DeriveKeys(input);
        chainKey = nextChainKey;
        cipher = new CipherState(key);
    }

    public byte[] EncryptAndHash(byte[] plaintext)
    {
        var ciphertext = plaintext;
        if (cipher != null)
        {
            ciphertext = new byte[plaintext.Length + Noise.TagLength];
            cipher.Encrypt(Hash, plaintext, ciphertext);
        }
        MixHash(ciphertext);
        return ciphertext;
    }

    /// <summary>Returns null on failed authentication.</summary>
    public byte[]? DecryptAndHash(byte[] ciphertext)
    {
        var plaintext = ciphertext;
        if (cipher != null)
        {
            plaintext = new byte[Math.Max(ciphertext.Length - Noise.TagLength, 0)];
            if (!cipher.TryDecrypt(Hash, ciphertext, plaintext))
            {
                return null;
            }
        }
        MixHash(ciphertext);
        return plaintext;
    }

    public (CipherState Initiator, CipherState Responder) Split()
    {
        var (initiator, responder) = DeriveKeys(Array.Empty<byte>());
        return (new CipherState(initiator), new CipherState(responder));
    }

    private (byte[] First, byte[] Second) DeriveKeys(byte[] input)
    {
        using var extractor = new HMACSHA256(chainKey);
        using var expander = new HMACSHA256(extractor.ComputeHash(input));
        var first = expander.ComputeHash(new byte[] { 1 });
        return (first, expander.ComputeHash(Bytes.Concat(first, new byte[] { 2 })));
    }
}

internal static class Bytes
{
    public static byte[] Concat(ReadOnlySpan<byte> first, ReadOnlySpan<byte> second)
    {
        var bytes = new byte[first.Length + second.Length];
        first.CopyTo(bytes);
        second.CopyTo(bytes.AsSpan(first.Length));
        return bytes;
    }
}
