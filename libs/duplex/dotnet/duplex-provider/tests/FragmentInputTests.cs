using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentInputTests : FragmentInputSetup
{
    [Theory]
    [InlineData(FirstFragmentLength)]
    [InlineData(16)]
    [InlineData(64)]
    public void should_keep_fragments_when_the_caller_reuses_its_batches(int fragmentLength)
    {
        var open = EncodeFrame(encoder => encoder.WriteControl(CreateOpen(Calculation.Definition)));
        ReceiveFragments(open, fragmentLength, 0);
        Assert.NotNull(channel.Connection);

        var text = string.Concat(Enumerable.Range(0, 100));
        ReceiveFragments(EncodeLogFrame(text), fragmentLength, Connection);

        Assert.Equal([text], texts);
    }

    [Fact]
    public void should_join_an_open_from_fragments_of_one_batch()
    {
        var open = EncodeFrame(encoder => encoder.WriteControl(CreateOpen(Calculation.Definition)));

        transport.Receive(EncodeFragmentsBeforePing(open, 0));
        hub.RunReadyWork();

        Assert.NotNull(channel.Connection);
    }

    [Fact]
    public void should_join_a_notification_from_fragments_of_one_batch()
    {
        Open(transport, Calculation.Definition);

        transport.Receive(EncodeFragmentsBeforePing(EncodeLogFrame("text"), Connection));
        hub.RunReadyWork();

        Assert.Equal(["text"], texts);
    }
}
