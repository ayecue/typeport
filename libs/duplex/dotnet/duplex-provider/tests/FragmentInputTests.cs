using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentInputTests
{
    [Theory]
    [InlineData(FirstFragmentLength)]
    [InlineData(16)]
    [InlineData(64)]
    public void should_keep_fragments_when_the_caller_reuses_its_batches(int fragmentLength)
    {
        var fixture = new FragmentInputSetup();
        var open = EncodeFrame(encoder => encoder.WriteControl(CreateOpen(Calculation.Definition)));
        fixture.ReceiveFragments(open, fragmentLength, 0);
        Assert.NotNull(fixture.channel.Connection);

        var text = string.Concat(Enumerable.Range(0, 100));
        fixture.ReceiveFragments(
            FragmentInputSetup.EncodeLogFrame(text),
            fragmentLength,
            Connection
        );

        Assert.Equal([text], fixture.texts);
    }

    [Fact]
    public void should_join_an_open_from_fragments_of_one_batch()
    {
        var fixture = new FragmentInputSetup();
        var open = EncodeFrame(encoder => encoder.WriteControl(CreateOpen(Calculation.Definition)));

        fixture.transport.Receive(FragmentInputSetup.EncodeFragmentsBeforePing(open, 0));
        fixture.hub.RunReadyWork();

        Assert.NotNull(fixture.channel.Connection);
    }

    [Fact]
    public void should_join_a_notification_from_fragments_of_one_batch()
    {
        var fixture = new FragmentInputSetup();
        Open(fixture.transport, Calculation.Definition);

        fixture.transport.Receive(
            FragmentInputSetup.EncodeFragmentsBeforePing(
                FragmentInputSetup.EncodeLogFrame("text"),
                Connection
            )
        );
        fixture.hub.RunReadyWork();

        Assert.Equal(["text"], fixture.texts);
    }
}
