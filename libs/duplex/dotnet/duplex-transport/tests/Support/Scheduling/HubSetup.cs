namespace Typeport.Duplex.Tests;

internal sealed class HubSetup
{
    internal static readonly TimeSpan Unlimited = TimeSpan.MaxValue;

    internal long now;
    internal long timestamp;
    internal readonly Hub hub;

    internal HubSetup() => hub = new Hub(() => now, () => timestamp);
}
