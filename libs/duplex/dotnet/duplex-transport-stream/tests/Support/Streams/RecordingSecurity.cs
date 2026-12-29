namespace Typeport.Duplex.IO.Stream.Tests.Support.Streams;

/// <summary>Records the received batches without passing them to the transport.</summary>
internal sealed class RecordingSecurity : ITransportSecurity, ISecureSession, IBatchOverhead
{
    public int BatchOverhead => 0;

    public List<byte[]> Received { get; } = [];

    public Action? OnReceive { get; set; }

    /// <summary>The first record that the transport submits.</summary>
    public byte[]? Handshake { get; init; }

    public SecurityLevel Level => default;

    public bool SignsBatches => false;

    public bool IsReady => true;

    public ISecureSession CreateSession(byte core) => this;

    public byte[]? StartHandshake() => Handshake;

    public byte[] Seal(byte[] batch) => batch;

    public bool TryReceive(byte[] received, out byte[]? batch, out byte[]? reply)
    {
        Received.Add(received);
        batch = reply = null;
        OnReceive?.Invoke();
        return true;
    }
}
