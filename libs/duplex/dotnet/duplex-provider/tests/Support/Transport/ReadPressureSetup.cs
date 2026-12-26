using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class ReadPressureSetup
{
    private protected readonly ControlledDriver driver = new();
    private protected readonly Hub hub = TransportSetup.CreateHub(() => 0);
}
