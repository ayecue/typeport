#nullable enable
using System.Collections.Generic;

namespace Typeport.Duplex.Strategy;

public interface IOrderedPlanner<TRoute>
{
    int TargetBytes { get; }
    bool CanWriteDirectly(IOrderedFrames<TRoute> outbox);
    List<PlannedSlice<TRoute>> Slices { get; }
    void Plan(IReadOnlyList<IOrderedFrames<TRoute>> ready);
}
