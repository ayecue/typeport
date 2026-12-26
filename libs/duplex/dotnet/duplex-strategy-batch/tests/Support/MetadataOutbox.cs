namespace Typeport.Duplex.Strategy.Batch.Tests;

/// <summary>The ranges of frames whose bytes don't exist.</summary>
internal sealed class MetadataOutbox : IOrderedFrames<string>
{
    private readonly Dictionary<int, int> frameEnds = [];
    private readonly string route;
    private int end;

    public MetadataOutbox(string route, params int[] sizes)
    {
        this.route = route;
        foreach (var size in sizes)
            AddFrame(size);
    }

    public List<FrameRun<string>> Runs { get; } = [];
    public int FirstRunIndex { get; private set; }
    public int UnsentStart { get; private set; }
    public int? NextPieceStart { get; private set; }
    public FrameRun<string>? FrontRun => FirstRunIndex < Runs.Count ? Runs[FirstRunIndex] : null;

    public int GetFrameEnd(int start) => frameEnds.TryGetValue(start, out var end) ? end : -1;

    public void AddFrame(int size, bool startsRun = false)
    {
        var start = end;
        end += size;
        frameEnds.Add(start, end);
        if (startsRun || FrontRun == null)
        {
            Runs.Add(new FrameRun<string>(route, end, start));
            return;
        }
        Runs[^1].End = end;
        Runs[^1].LastFrameStart = start;
    }

    public void Commit(PlannedSlice<string> slice)
    {
        if (slice.Piece == FragmentPiece.Continuation)
        {
            NextPieceStart = slice.End;
            return;
        }
        NextPieceStart = null;
        UnsentStart = slice.End;
        while (FrontRun?.End <= slice.End)
            FirstRunIndex++;
    }
}
