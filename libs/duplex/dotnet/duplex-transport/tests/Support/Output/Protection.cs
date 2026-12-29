namespace Typeport.Duplex.Tests;

internal sealed class Protection : ITransportSecurity, ISecureSession, IBatchOverhead
{
    public int Seals { get; private set; }
    public Action? OnSeal { get; set; }
    public bool IsReady => true;
    public SecurityLevel Level => SecurityLevel.Encryption;
    public bool SignsBatches => false;
    public int BatchOverhead => 1;

    public ISecureSession CreateSession(byte core) => this;

    public byte[]? StartHandshake() => null;

    public byte[] Seal(byte[] batch)
    {
        Seals++;
        OnSeal?.Invoke();
        return [0xAA, .. batch];
    }

    public bool TryReceive(byte[] received, out byte[]? batch, out byte[]? reply) =>
        throw new NotSupportedException();
}
