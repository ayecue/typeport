namespace Typeport.Duplex.TestSupport;

internal sealed class MemoryDriver : TestDriver
{
    public List<byte[]> SentBatches { get; } = new();

    public override Submission Submit(byte[] batch, ulong sequence)
    {
        SentBatches.Add(batch);
        return Submission.Untracked;
    }
}
