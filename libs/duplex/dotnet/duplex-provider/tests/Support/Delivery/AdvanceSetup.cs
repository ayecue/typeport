using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class AdvanceSetup : BindingSetup
{
    internal static readonly Location location = new(0, 0, 1);

    internal FixedDeadline RegisterOverdue(bool isReady = false)
    {
        var overdue = transport.RegisterStrategy(new FixedDeadline(isReady));
        channel.BindDelivery<FixedDeadline, int>(Location.MessageType, 80);
        return overdue;
    }
}
