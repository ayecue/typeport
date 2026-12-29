using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class SumCall(ScenarioOwner owner, IUpload<long, Unit, long> upload) : ScenarioCall
{
    public override bool IsCancelled => upload.Result.IsCanceled;

    public override JsonNode DescribeOutcome() =>
        ScenarioOutcome.DescribeTask(upload.Result, sum => ScenarioOutcome.DescribeResponse(sum));

    public override void Cancel() => upload.Dispose();

    public void WriteTerm(long term) => owner.Complete(upload.Writer.WriteAsync(term));

    public void Finish() => owner.Complete(upload.Writer.FinishAsync());
}
