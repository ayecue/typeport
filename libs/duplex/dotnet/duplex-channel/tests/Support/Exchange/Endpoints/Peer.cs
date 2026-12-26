using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Exchange;

internal sealed class Peer : TestDriver, IQueuingDriver, IReadControl
{
    private readonly TestFrames.Reader reader = new();

    public Peer(Hub hub, TransportOptions? monitoring = null) =>
        Transport = new Transport(hub, this, options: monitoring);

    private long queuedBytes;
    public Action? OnCapacity { get; set; }
    public long QueuedBytes
    {
        get
        {
            var callback = OnCapacity;
            OnCapacity = null;
            callback?.Invoke();
            return queuedBytes;
        }
        set => queuedBytes = value;
    }
    public Transport Transport { get; }
    public Peer? Remote { get; set; }
    public List<string> Frames { get; } = [];
    public bool RecordsFrames { get; set; } = true;
    public Action? OnSend { get; set; }
    public List<string> Reads { get; } = [];

    public void PauseReading() => Reads.Add("pause");

    public void ResumeReading() => Reads.Add("resume");

    public override Submission Submit(byte[] batch, ulong sequence)
    {
        if (RecordsFrames)
            Frames.AddRange(reader.Read(batch).SelectMany(slice => slice.Frames));
        OnSend?.Invoke();
        Remote?.Receiver.Receive(batch);
        return Submission.Untracked;
    }
}
