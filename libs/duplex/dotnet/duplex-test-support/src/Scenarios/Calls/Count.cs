using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class CountCall(ScenarioOwner owner, IDownload<Phase, uint, ulong> download)
    : ScenarioCall
{
    private readonly JsonObject outcome = new() { ["items"] = new JsonArray() };
    private bool hasEnded;

    public override bool IsCancelled => download.Result.IsCanceled;

    public override JsonNode DescribeOutcome() => outcome.DeepClone();

    public override void Cancel() => download.Dispose();

    public void Take(int count)
    {
        try
        {
            if (!outcome.ContainsKey("start"))
            {
                var start = owner.Complete(new ValueTask<Phase>(download.Start));
                outcome["start"] = start.ToString();
            }
            for (var index = 0; index < count; index++)
            {
                TakeNext();
            }
        }
        catch (ChannelException error)
        {
            hasEnded = true;
            foreach (var (name, value) in ScenarioOutcome.DescribeError(error).AsObject())
            {
                outcome[name] = value?.DeepClone();
            }
        }
    }

    private void TakeNext()
    {
        if (hasEnded)
        {
            throw new InvalidOperationException("the stream ended");
        }
        var item = owner.Complete(download.ReadAsync());
        if (item.HasValue)
        {
            outcome["items"]!.AsArray().Add(item.Value);
            return;
        }
        outcome["end"] = owner.Complete(new ValueTask<ulong>(download.Result));
        hasEnded = true;
    }
}
