namespace Typeport.Duplex.TestSupport;

/// <summary>Two transports on one hub. The test inspects and blocks the output of the local one.</summary>
internal sealed class TransportPair
{
    private readonly TestFrames.Reader reader = new();
    private readonly QueuingDriver remoteDriver = new();
    private long now;

    public TransportPair()
    {
        Hub = TransportSetup.CreateHub(() => now);
        Local = new Transport(Hub, Driver);
        Remote = new Transport(Hub, remoteDriver);
    }

    public Hub Hub { get; }

    public QueuingDriver Driver { get; } = new();

    public Transport Local { get; }

    public Transport Remote { get; }

    /// <summary>The messages the local transport has sent since the last clear.</summary>
    public List<string> SentMessages { get; } = [];

    /// <summary>Runs both transports until neither has output left.</summary>
    public void Run()
    {
        do Hub.RunReadyWork();
        while (Forward(Driver, Remote) | Forward(remoteDriver, Local));
    }

    public void Advance(long milliseconds)
    {
        now += milliseconds;
        Run();
    }

    public void Block() => Driver.QueuedBytes = 16 << 20;

    public void Unblock()
    {
        Driver.QueuedBytes = 0;
        Local.ResumeWrites();
        Run();
    }

    private bool Forward(QueuingDriver source, Transport target)
    {
        var batches = source.SentBatches.ToArray();
        source.SentBatches.Clear();
        foreach (var batch in batches)
        {
            if (source == Driver)
                SentMessages.AddRange(
                    reader
                        .Read(batch)
                        .SelectMany(slice => slice.Frames)
                        .Where(frame => frame.StartsWith("Message("))
                );
            target.Receive(batch);
        }
        return batches.Length != 0;
    }
}
