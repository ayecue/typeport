namespace Typeport.Duplex.Tests;

public abstract class HubSetup
{
    private protected static readonly TimeSpan Unlimited = TimeSpan.MaxValue;

    private protected long now;
    private protected long timestamp;
    private protected readonly Hub hub;

    private protected HubSetup() => hub = new Hub(() => now, () => timestamp);
}
