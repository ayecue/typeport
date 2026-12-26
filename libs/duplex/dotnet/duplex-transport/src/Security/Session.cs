#nullable enable
using Typeport.Duplex.Internal.Frames;

namespace Typeport.Duplex.Internal.Network;

internal sealed class TransportSession
{
    private readonly ITransportSecurity? security;
    private readonly ISecureSession? session;

    public TransportSession(ITransportSecurity? security)
    {
        this.security = security;
        BatchOverhead = security == null ? 0 : (security as IBatchOverhead)?.BatchOverhead;
        session = security?.CreateSession(BatchWriter.CoreMajor);
    }

    public int? BatchOverhead { get; }

    public ErrorCode? EndReason { get; private set; }

    public void End(ErrorCode reason) => EndReason ??= reason;

    public bool CanSend() => EndReason == null && session?.IsReady != false;

    public byte[]? StartHandshake() => session?.StartHandshake();

    public byte[] Seal(byte[] batch) => session == null ? batch : session.Seal(batch);

    public bool TryReceive(byte[] input, out byte[]? batch, out byte[]? reply)
    {
        if (session != null)
            return session.TryReceive(input, out batch, out reply);
        batch = input;
        reply = null;
        return true;
    }

    /// <summary>Code generated before 0.6 does not specify whether batches must be signed, so it is rejected.</summary>
    internal bool MatchesSecurity(SecurityLevel? minimum, bool? signed) =>
        minimum == null
        || (
            security != null
            && security.Level >= minimum
            && signed is { } required
            && (!required || security.SignsBatches)
        );
}
