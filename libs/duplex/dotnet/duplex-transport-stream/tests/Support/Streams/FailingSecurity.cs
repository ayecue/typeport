namespace Typeport.Duplex.IO.Stream.Tests.Support.Streams;

internal sealed class FailingSecurity(Exception error) : ITransportSecurity
{
    public SecurityLevel Level => default;

    public bool SignsBatches => false;

    public ISecureSession CreateSession(byte core) => throw error;
}
