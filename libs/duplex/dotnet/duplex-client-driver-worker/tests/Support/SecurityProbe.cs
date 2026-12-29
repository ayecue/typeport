namespace Typeport.Duplex.Client.Driver.Worker.Tests.Support;

internal sealed class SecurityProbe : ITransportSecurity
{
    public List<byte> Cores { get; } = new();

    public SecurityLevel Level => SecurityLevel.Encryption;

    public bool SignsBatches => false;

    public ISecureSession CreateSession(byte core)
    {
        Cores.Add(core);
        return new SessionProbe();
    }

    private sealed class SessionProbe : ISecureSession
    {
        public bool IsReady => true;

        public byte[]? StartHandshake() => null;

        public byte[] Seal(byte[] batch) => batch;

        public bool TryReceive(byte[] input, out byte[]? batch, out byte[]? reply)
        {
            batch = input;
            reply = null;
            return true;
        }
    }
}
