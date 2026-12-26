using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public abstract class AdvanceSetup : BindingSetup
{
    private protected static readonly Location location = new(0, 0, 1);

    private protected FixedDeadline RegisterOverdue(bool isReady = false)
    {
        var overdue = transport.RegisterStrategy(new FixedDeadline(isReady));
        channel.BindDelivery<FixedDeadline, int>(Location.MessageType, 80);
        return overdue;
    }
}
