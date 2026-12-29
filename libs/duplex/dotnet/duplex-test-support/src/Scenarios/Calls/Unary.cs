using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class UnaryCall<T> : ScenarioCall
{
    private readonly CancellationTokenSource cancellation = new();
    private readonly Task<T> response;
    private readonly Func<T, JsonNode> describe;

    public UnaryCall(Func<CancellationToken, Task<T>> start, Func<T, JsonNode> describe)
    {
        this.describe = describe;
        response = start(cancellation.Token);
    }

    public override bool IsCancelled => response.IsCanceled;

    public override JsonNode DescribeOutcome() => ScenarioOutcome.DescribeTask(response, describe);

    public override void Cancel() => cancellation.Cancel();
}
