using Typeport.Duplex.Security;
using Typeport.Duplex.TestSupport.Drivers;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientNoise
{
    private static bool IsEnabled => Environment.GetEnvironmentVariable("ENCRYPTION") == "noise";

    public static NoiseSecurity? CreateServer() =>
        IsEnabled ? TestSecurity.CreateProviderNoise(signedBatches: false) : null;

    public static NoiseSecurity? CreateClient() =>
        IsEnabled ? TestSecurity.CreateClientNoise(signedBatches: false) : null;
}
