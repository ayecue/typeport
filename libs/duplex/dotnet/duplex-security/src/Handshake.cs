#nullable enable
using System;
using System.Text;
using Org.BouncyCastle.Math.EC.Rfc8032;

namespace Typeport.Duplex.Security;

internal sealed class HandshakeOutcome
{
    public HandshakeOutcome(CipherState sendCipher, CipherState receiveCipher, byte[]? remote)
    {
        SendCipher = sendCipher;
        ReceiveCipher = receiveCipher;
        RemoteIdentity = remote;
    }

    public CipherState SendCipher { get; }

    public CipherState ReceiveCipher { get; }

    /// <summary>Null if the peer has no identity.</summary>
    public byte[]? RemoteIdentity { get; }
}

/// <summary>The Noise pattern XX, with each side's identity as the payload of its last message.</summary>
internal sealed class Handshake
{
    private const byte IdentityFlag = 0b01;
    private const byte SignsBatchesFlag = 0b10;
    private const int EncryptedKeyLength = Noise.KeyLength + Noise.TagLength;
    private static readonly int IdentityLength = 1 + Ed25519.PublicKeySize + Ed25519.SignatureSize;

    private static readonly byte[] IdentityContext = Encoding.ASCII.GetBytes("duplex identity");

    private readonly NoiseSecurity security;
    private readonly SymmetricState state;
    private readonly KeyPair staticKey;
    private readonly KeyPair ephemeral;
    private byte[] remoteEphemeral = Array.Empty<byte>();
    private int messageCount;

    public Handshake(NoiseSecurity security, byte[] prologue, KeyPair staticKey, KeyPair ephemeral)
    {
        this.security = security;
        state = new SymmetricState(prologue);
        this.staticKey = staticKey;
        this.ephemeral = ephemeral;
    }

    public HandshakeOutcome? Outcome { get; private set; }

    public byte[] Start()
    {
        messageCount = 1;
        state.MixHash(ephemeral.PublicKey);
        return Bytes.Concat(ephemeral.PublicKey, state.EncryptAndHash(Array.Empty<byte>()));
    }

    /// <summary>Returns false for an invalid message or an untrusted sender.</summary>
    public bool TryRead(byte[] message, out byte[]? reply)
    {
        reply = null;
        switch (security.Role, messageCount)
        {
            case (SecurityRole.Responder, 0):
                messageCount = 2;
                return TryReadFirst(message, out reply);
            case (SecurityRole.Initiator, 1):
                messageCount = 3;
                return TryReadSecond(message, out reply);
            case (SecurityRole.Responder, 2):
                messageCount = 3;
                return TryReadThird(message);
            default:
                return false;
        }
    }

    private bool TryReadFirst(byte[] message, out byte[]? reply)
    {
        reply = null;
        if (!TryReadEphemeral(message) || state.DecryptAndHash(message[Noise.KeyLength..]) == null)
        {
            return false;
        }
        state.MixHash(ephemeral.PublicKey);
        if (!TryMixAgreement(ephemeral, remoteEphemeral))
        {
            return false;
        }
        var encryptedKey = state.EncryptAndHash(staticKey.PublicKey);
        if (!TryMixAgreement(staticKey, remoteEphemeral))
        {
            return false;
        }
        reply = Bytes.Concat(
            Bytes.Concat(ephemeral.PublicKey, encryptedKey),
            state.EncryptAndHash(CreateIdentityPayload())
        );
        return true;
    }

    private bool TryReadSecond(byte[] message, out byte[]? reply)
    {
        reply = null;
        if (
            !TryReadEphemeral(message)
            || !TryMixAgreement(ephemeral, remoteEphemeral)
            || !TryReadPeer(message[Noise.KeyLength..], out var remote)
        )
        {
            return false;
        }
        var encryptedKey = state.EncryptAndHash(staticKey.PublicKey);
        if (!TryMixAgreement(staticKey, remoteEphemeral))
        {
            return false;
        }
        reply = Bytes.Concat(encryptedKey, state.EncryptAndHash(CreateIdentityPayload()));
        var (initiator, responder) = state.Split();
        Outcome = new HandshakeOutcome(initiator, responder, remote);
        return true;
    }

    private bool TryReadThird(byte[] message)
    {
        if (!TryReadPeer(message, out var remote))
        {
            return false;
        }
        var (initiator, responder) = state.Split();
        Outcome = new HandshakeOutcome(responder, initiator, remote);
        return true;
    }

    private bool TryReadEphemeral(byte[] message)
    {
        if (message.Length < Noise.KeyLength)
        {
            return false;
        }
        remoteEphemeral = message[..Noise.KeyLength];
        state.MixHash(remoteEphemeral);
        return true;
    }

    private bool TryReadPeer(byte[] message, out byte[]? remote)
    {
        remote = null;
        if (message.Length < EncryptedKeyLength)
        {
            return false;
        }
        var remoteStatic = state.DecryptAndHash(message[..EncryptedKeyLength]);
        if (remoteStatic == null || !TryMixAgreement(ephemeral, remoteStatic))
        {
            return false;
        }
        var signedHash = state.Hash;
        var payload = state.DecryptAndHash(message[EncryptedKeyLength..]);
        return payload != null
            && TryReadIdentity(payload, signedHash, out remote)
            && security.Trusts(remote);
    }

    private bool TryReadIdentity(byte[] payload, byte[] signedHash, out byte[]? remote)
    {
        remote = null;
        if (payload.Length == 0)
        {
            return false;
        }
        var flags = payload[0];
        var signsBatches = (flags & SignsBatchesFlag) != 0;
        if (
            (flags & ~(IdentityFlag | SignsBatchesFlag)) != 0
            || signsBatches != security.SignsBatches
        )
        {
            return false;
        }
        if ((flags & IdentityFlag) == 0)
        {
            return !signsBatches;
        }
        if (payload.Length != IdentityLength)
        {
            return false;
        }
        var signedBytes = Bytes.Concat(IdentityContext, signedHash);
        if (
            !Ed25519.Verify(
                payload,
                1 + Ed25519.PublicKeySize,
                payload,
                1,
                signedBytes,
                0,
                signedBytes.Length
            )
        )
        {
            return false;
        }
        remote = payload[1..(1 + Ed25519.PublicKeySize)];
        return true;
    }

    private byte[] CreateIdentityPayload()
    {
        var flags = security.SignsBatches ? SignsBatchesFlag : (byte)0;
        if (security.PublicKey == null)
        {
            return new[] { flags };
        }
        var signature = security.Sign(Bytes.Concat(IdentityContext, state.Hash));
        var identity = Bytes.Concat(security.PublicKey, signature);
        return Bytes.Concat(new[] { (byte)(flags | IdentityFlag) }, identity);
    }

    private bool TryMixAgreement(KeyPair key, byte[] publicKey)
    {
        var agreement = key.ComputeSharedSecret(publicKey);
        if (agreement == null)
        {
            return false;
        }
        state.MixKey(agreement);
        return true;
    }
}
