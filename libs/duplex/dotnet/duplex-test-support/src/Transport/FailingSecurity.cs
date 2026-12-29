namespace Typeport.Duplex.TestSupport;

public sealed class FailingSecurity(Exception error) : ITransportSecurity
{
    public SecurityLevel Level => default;

    public bool SignsBatches => false;

    public ISecureSession CreateSession(byte core) => throw error;
}
