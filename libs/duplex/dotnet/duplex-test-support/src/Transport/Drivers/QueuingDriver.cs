namespace Typeport.Duplex.TestSupport;

internal sealed class QueuingDriver : TestDriver, IQueuingDriver
{
    private readonly TestFrames.Reader reader = new();

    public Transport? Transport { get; set; }

    private long bytes;
    public Action? OnRandom { get; set; }
    public Action? OnSend { get; set; }
    public Action? OnCapacity { get; set; }

    public long QueuedBytes
    {
        get
        {
            var callback = OnCapacity;
            OnCapacity = null;
            callback?.Invoke();
            return bytes;
        }
        set => bytes = value;
    }

    public List<byte[]> SentBatches { get; } = new();

    /// <summary>Counts the sent batches as queued.</summary>
    public bool HasStalledPeer { get; set; }

    public override Submission Submit(byte[] batch, ulong sequence)
    {
        SentBatches.Add(batch);
        if (HasStalledPeer)
        {
            QueuedBytes += batch.Length;
        }
        var callback = OnSend;
        OnSend = null;
        callback?.Invoke();
        return Submission.Untracked;
    }

    /// <summary>Omits the frames without a role in these tests and the fields of an ack.</summary>
    public List<string> ReadFrames()
    {
        var frames = SentBatches
            .SelectMany(reader.Read)
            .SelectMany(batch => batch.Frames)
            .Where(frame => frame != "Listen")
            .Select(frame => frame.StartsWith("Ack(") ? "Ack" : frame)
            .ToList();
        SentBatches.Clear();
        return frames;
    }

    public byte[] RandomBytes { get; } = new byte[16];

    public int IdentityCount { get; private set; }

    public override byte[] GetRandomBytes()
    {
        IdentityCount++;
        var callback = OnRandom;
        OnRandom = null;
        callback?.Invoke();
        return RandomBytes;
    }
}
