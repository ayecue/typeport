using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal class FragmentTransport
{
    internal readonly Hub hub = TransportSetup.CreateHub(() => 0);
    internal readonly Transport transport;

    internal FragmentTransport() => transport = new Transport(hub, new MemoryDriver());
}
