#nullable enable
using System;
using System.Buffers.Binary;
using System.Security.Cryptography;
using System.Text;
using Org.BouncyCastle.Crypto;
using Org.BouncyCastle.Crypto.Parameters;
using Org.BouncyCastle.Math.EC.Rfc7748;
using ChaCha20Poly1305 = Org.BouncyCastle.Crypto.Modes.ChaCha20Poly1305;

namespace Typeport.Duplex.Security;

internal static class NoiseLengths
{
    public const int Key = 32;
    public const int Tag = 16;
}

internal sealed class KeyPair
{
    private readonly byte[] secret;

    public KeyPair(byte[] secret)
    {
        this.secret = secret;
        PublicKey = new byte[NoiseLengths.Key];
        X25519.ScalarMultBase(secret, 0, PublicKey, 0);
    }

    public byte[] PublicKey { get; }

    /// <summary>Returns null for a low-order public key, whose shared secret is predictable.</summary>
    public byte[]? Agree(byte[] publicKey)
    {
        var agreement = new byte[NoiseLengths.Key];
        return X25519.CalculateAgreement(secret, 0, publicKey, 0, agreement, 0) ? agreement : null;
    }
}

internal sealed class CipherState
{
    private const int NonceLength = 12;
    private const int CounterOffset = 4;

    private readonly ChaCha20Poly1305 cipher = new ChaCha20Poly1305();
    private readonly KeyParameter key;
    private ulong counter;

    public CipherState(byte[] key)
    {
        this.key = new KeyParameter(key);
    }

    /// <summary><paramref name="output"/> receives the ciphertext followed by its tag.</summary>
    public void Encrypt(
        byte[] associatedData,
        ArraySegment<byte> plaintext,
        byte[] output,
        int offset
    )
    {
        InitializeCipher(true, associatedData);
        var length = Process(plaintext, output, offset);
        cipher.DoFinal(output, offset + length);
        counter++;
    }

    /// <summary>Returns false on failed authentication, after which <paramref name="output"/> must not be used.</summary>
    public bool TryDecrypt(
        byte[] associatedData,
        ArraySegment<byte> ciphertext,
        byte[] output,
        int offset
    )
    {
        if (ciphertext.Count < NoiseLengths.Tag)
        {
            return false;
        }
        InitializeCipher(false, associatedData);
        var length = Process(ciphertext, output, offset);
        try
        {
            cipher.DoFinal(output, offset + length);
        }
        catch (InvalidCipherTextException)
        {
            return false;
        }
        counter++;
        return true;
    }

    private int Process(ArraySegment<byte> input, byte[] output, int offset) =>
        cipher.ProcessBytes(input.Array, input.Offset, input.Count, output, offset);

    private void InitializeCipher(bool encrypts, byte[] associatedData)
    {
        var nonce = new byte[NonceLength];
        BinaryPrimitives.WriteUInt64LittleEndian(nonce.AsSpan(CounterOffset), counter);
        cipher.Init(encrypts, new AeadParameters(key, NoiseLengths.Tag * 8, nonce, associatedData));
    }
}

internal sealed class SymmetricState
{
    private static readonly byte[] ProtocolName = Encoding.ASCII.GetBytes(
        "Noise_XX_25519_ChaChaPoly_SHA256"
    );

    private byte[] chainingKey = ProtocolName;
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
        var (nextChainingKey, key) = DeriveKeys(input);
        chainingKey = nextChainingKey;
        cipher = new CipherState(key);
    }

    public byte[] EncryptAndHash(byte[] plaintext)
    {
        var ciphertext = plaintext;
        if (cipher != null)
        {
            ciphertext = new byte[plaintext.Length + NoiseLengths.Tag];
            cipher.Encrypt(Hash, plaintext, ciphertext, 0);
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
            plaintext = new byte[Math.Max(ciphertext.Length - NoiseLengths.Tag, 0)];
            if (!cipher.TryDecrypt(Hash, ciphertext, plaintext, 0))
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
        using var extractor = new HMACSHA256(chainingKey);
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
