using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Driver;

internal class StartupDriver : TestDriver, IStreamWindow
{
    public string Flavour { get; set; } = "memory";
    public override string Name => Flavour;
    public uint StreamWindow { get; set; } = 128;
    public WriteCompletion Completion { get; set; } = WriteCompletion.Untracked;
    public override WriteCompletion WriteCompletion => Completion;
    public int StartCount { get; private set; }
    public int DisposeCount { get; private set; }
    public Action<IDriverReceiver>? OnStart { get; set; }
    public Action? OnDispose { get; set; }
    public List<byte[]> Records { get; } = [];
    public List<ulong> Sequences { get; } = [];
    public Submission Result { get; set; } = Submission.Untracked;

    public override void Start(IDriverReceiver receiver)
    {
        StartCount++;
        base.Start(receiver);
        OnStart?.Invoke(receiver);
    }

    public override Submission Submit(byte[] record, ulong sequence)
    {
        Assert.NotNull(Receiver);
        Records.Add(record);
        Sequences.Add(sequence);
        return Result;
    }

    public override void Dispose()
    {
        DisposeCount++;
        OnDispose?.Invoke();
    }
}
