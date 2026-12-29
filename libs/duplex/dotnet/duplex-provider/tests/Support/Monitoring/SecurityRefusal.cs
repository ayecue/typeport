namespace Typeport.Duplex.Tests;

internal sealed class SecurityRefusal : ITransportSecurity, ISecureSession
{
    public SecurityLevel Level => SecurityLevel.Encryption;

    public bool SignsBatches => true;

    public bool IsReady => true;

    public ISecureSession CreateSession(byte core) => this;

    public byte[]? StartHandshake() => null;

    public byte[] Seal(byte[] batch) => batch;

    public bool TryReceive(byte[] input, out byte[]? batch, out byte[]? reply)
    {
        batch = reply = null;
        return false;
    }
}
