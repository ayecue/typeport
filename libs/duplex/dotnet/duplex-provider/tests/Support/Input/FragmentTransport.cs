using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class FragmentTransport
{
    private protected readonly Hub hub = TransportSetup.CreateHub(() => 0);
    private protected readonly Transport transport;

    private protected FragmentTransport() => transport = new Transport(hub, new MemoryDriver());
}
