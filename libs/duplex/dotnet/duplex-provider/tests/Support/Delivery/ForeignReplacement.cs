using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class ForeignReplacement(FirstValue source) : FirstValue
{
    public override void Offer(IOffer offer) => offer.Store(_ => Assert.Fail(), source.Pending);
}
