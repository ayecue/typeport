#nullable enable
using System;
using System.Buffers;
using System.Text;
using Org.BouncyCastle.Math.EC.Rfc8032;

namespace Typeport.Duplex.Security;

internal sealed class SecureSession : ISecureSession
{
    /// <summary>The core major and a slice count of zero.</summary>
    private const int HandshakeHeaderLength = 2;

    private static readonly byte[] Prologue = Encoding.ASCII.GetBytes("duplex");
    private static readonly byte[] BatchContext = Encoding.ASCII.GetBytes("duplex batch");

    private readonly NoiseSecurity security;
    private readonly byte core;
    private Handshake? handshake;
    private HandshakeOutcome? outcome;

    public SecureSession(NoiseSecurity security, byte core)
    {
        this.security = security;
        this.core = core;
        handshake = new Handshake(
            security,
            Bytes.Concat(Prologue, new[] { core }),
            CreateKey(),
            CreateKey()
        );
    }

    public bool IsReady => outcome != null;

    public byte[]? StartHandshake() =>
        security.Role == SecurityRole.Initiator && handshake != null
            ? CreateHandshakeBatch(handshake.Start())
            : null;

    public byte[] Seal(byte[] batch)
    {
        if (outcome == null)
        {
            throw new InvalidOperationException("the handshake isn't complete");
        }
        var headerLength =
            MeasureHeader(batch) ?? throw new ArgumentException("no batch", nameof(batch));
        var signedLength = batch.Length + Noise.TagLength;
        var sealedBatch = new byte[
            signedLength + (security.SignsBatches ? Ed25519.SignatureSize : 0)
        ];
        var header = batch.AsSpan(0, headerLength);
        header.CopyTo(sealedBatch);
        outcome.SendCipher.Encrypt(
            header,
            batch.AsSpan(headerLength),
            sealedBatch.AsSpan(headerLength, batch.Length - headerLength + Noise.TagLength)
        );
        if (security.SignsBatches)
        {
            var totalSigned = BatchContext.Length + signedLength;
            var rented = ArrayPool<byte>.Shared.Rent(totalSigned);
            try
            {
                Buffer.BlockCopy(BatchContext, 0, rented, 0, BatchContext.Length);
                Buffer.BlockCopy(sealedBatch, 0, rented, BatchContext.Length, signedLength);
                security.SignInto(rented, totalSigned, sealedBatch, signedLength);
            }
            finally
            {
                ArrayPool<byte>.Shared.Return(rented);
            }
        }
        return sealedBatch;
    }

    public bool TryReceive(byte[] received, out byte[]? batch, out byte[]? reply)
    {
        batch = null;
        reply = null;
        if (!(MeasureHeader(received) is { } headerLength))
        {
            return true;
        }
        var isTrusted =
            headerLength == HandshakeHeaderLength && received[1] == 0
                ? TryReadHandshake(received[headerLength..], out reply)
                : outcome == null || TryUnseal(outcome, received, headerLength, out batch);
        if (!isTrusted)
        {
            handshake = null;
            outcome = null;
        }
        return isTrusted;
    }

    private bool TryReadHandshake(byte[] message, out byte[]? reply)
    {
        reply = null;
        if (handshake == null)
        {
            return true;
        }
        if (!handshake.TryRead(message, out var next))
        {
            return false;
        }
        if (next != null)
        {
            reply = CreateHandshakeBatch(next);
        }
        if (handshake.Outcome != null)
        {
            outcome = handshake.Outcome;
            handshake = null;
        }
        return true;
    }

    private bool TryUnseal(
        HandshakeOutcome outcome,
        byte[] sealedBatch,
        int headerLength,
        out byte[]? batch
    )
    {
        batch = null;
        var end = sealedBatch.Length;
        if (security.SignsBatches)
        {
            end -= Ed25519.SignatureSize;
            if (end < headerLength)
            {
                return false;
            }
            var totalSigned = BatchContext.Length + end;
            var rented = ArrayPool<byte>.Shared.Rent(totalSigned);
            try
            {
                Buffer.BlockCopy(BatchContext, 0, rented, 0, BatchContext.Length);
                Buffer.BlockCopy(sealedBatch, 0, rented, BatchContext.Length, end);
                if (
                    !Ed25519.Verify(
                        sealedBatch,
                        end,
                        outcome.RemoteIdentity,
                        0,
                        rented,
                        0,
                        totalSigned
                    )
                )
                {
                    return false;
                }
            }
            finally
            {
                ArrayPool<byte>.Shared.Return(rented);
            }
        }
        if (end - headerLength < Noise.TagLength)
        {
            return false;
        }
        var header = sealedBatch.AsSpan(0, headerLength);
        var plaintext = new byte[end - Noise.TagLength];
        header.CopyTo(plaintext);
        if (
            !outcome.ReceiveCipher.TryDecrypt(
                header,
                sealedBatch.AsSpan(headerLength, end - headerLength),
                plaintext.AsSpan(headerLength)
            )
        )
        {
            return false;
        }
        batch = plaintext;
        return true;
    }

    private KeyPair CreateKey()
    {
        var secret = new byte[Noise.KeyLength];
        security.FillRandomBytes(secret);
        return new KeyPair(secret);
    }

    private byte[] CreateHandshakeBatch(byte[] message) =>
        Bytes.Concat(new byte[] { core, 0 }, message);

    /// <summary>The core major and slice count, which are not encrypted.</summary>
    private static int? MeasureHeader(byte[] batch)
    {
        if (batch.Length < 2)
        {
            return null;
        }
        var offset = 1;
        for (var index = 0; index < 5; index++)
        {
            if (offset >= batch.Length)
            {
                return null;
            }
            var current = batch[offset++];
            if (index == 4 && current > 0x0f)
            {
                return null;
            }
            if ((current & 0x80) == 0)
            {
                return offset;
            }
        }
        return null;
    }
}
