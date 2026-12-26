#nullable enable
using System.Collections.Generic;

namespace Typeport.Duplex.Strategy;

public interface IOrderedFrames<TRoute>
{
    List<FrameRun<TRoute>> Runs { get; }
    FrameRun<TRoute>? FrontRun { get; }
    int FirstRunIndex { get; }
    int UnsentStart { get; }
    int? NextPieceStart { get; }
    int GetFrameEnd(int start);
}
