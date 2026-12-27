using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class ForeignReplacement(FirstValue source) : FirstValue
{
    public override void Submit(IDeliverySubmission submission) =>
        submission.Store(_ => Assert.Fail(), source.Pending);
}
