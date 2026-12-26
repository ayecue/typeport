using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioEndpoint
{
    private readonly MemoryDriver driver = new();
    private readonly TestFrames.Reader reader = new();

    public ScenarioEndpoint(
        Hub hub,
        Role role,
        ScenarioSettings settings,
        ITransportSecurity? security,
        TransportOptions? monitoring
    )
    {
        Transport = new Transport(hub, driver, security, monitoring);
        Peer = settings.Protocol.CreatePeer(role, Transport, settings, ReceivedMessages);
    }

    public Transport Transport { get; }

    public ScenarioPeer Peer { get; }

    public JsonArray ReceivedMessages { get; } = [];

    public List<byte[]> TakeBatches()
    {
        var batches = driver.SentBatches.ToList();
        driver.SentBatches.Clear();
        return batches;
    }

    public List<TestBatch> ReadBatches() => TakeBatches().SelectMany(reader.Read).ToList();
}
