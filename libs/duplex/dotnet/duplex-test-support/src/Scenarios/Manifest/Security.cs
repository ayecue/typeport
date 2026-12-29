namespace Typeport.Duplex.TestSupport;

internal static class SecurityScenarios
{
    public static readonly string[] Names =
    [
        "secure-protocol-closes-on-an-encrypted-transport",
        "secure-protocol-serves-over-an-authenticated-transport",
        "secure-transport-carries-messages",
        "secure-transport-carries-signed-batches",
        "secure-transport-closes-on-a-forged-batch",
        "secure-transport-closes-on-an-untrusted-identity",
    ];
}
