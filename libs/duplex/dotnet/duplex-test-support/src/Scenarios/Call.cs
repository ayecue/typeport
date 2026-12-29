using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal abstract class ScenarioCall
{
    public abstract bool IsCancelled { get; }

    public abstract JsonNode DescribeOutcome();

    public abstract void Cancel();
}
