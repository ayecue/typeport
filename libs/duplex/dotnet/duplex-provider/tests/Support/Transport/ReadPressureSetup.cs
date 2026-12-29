using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class ReadPressureSetup
{
    internal readonly ControlledDriver driver = new();
    internal readonly Hub hub = TransportSetup.CreateHub(() => 0);
}
