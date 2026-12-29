using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Exchange;

public class FragmentOrderTests
{
    [Fact]
    public void should_append_all_released_messages_before_a_pause_can_deliver_more()
    {
        var fixture = new FragmentOrderSetup();
        var driver = new ControlledDriver();
        var transport = new Transport(fixture.hub, driver);
        fixture.Open(transport);
        var frame = FragmentSetup.EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("first"))
            )
        );
        driver.OnPause = () => transport.Receive(FragmentOrderSetup.EncodeLogs(1, "last"));
        transport.Receive(FragmentSetup.EncodeFragment(frame, 0, 5));
        transport.Receive(FragmentOrderSetup.EncodeLogs(5000, "earlier"));
        fixture.hub.RunReadyWork();
        Assert.Empty(driver.Events);
        Assert.Empty(fixture.handlers.Events);

        transport.Receive(FragmentSetup.EncodeFragment(frame, 5, frame.Length));
        fixture.hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
        Assert.Equal(5002, fixture.handlers.Events.Count);
        Assert.Equal("first", fixture.handlers.Events[0]);
        Assert.Equal("last", fixture.handlers.Events[^1]);
        Assert.All(
            fixture.handlers.Events.GetRange(1, 5000),
            value => Assert.Equal("earlier", value)
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_enforce_the_shared_incoming_limit_without_read_control(bool behindFragment)
    {
        var fixture = new FragmentOrderSetup();
        var driver = new MemoryDriver();
        var transport = new Transport(fixture.hub, driver);
        var channel = fixture.Open(transport);
        driver.SentBatches.Clear();
        var mark = behindFragment ? transport.Order.Reserve() : null;
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                FragmentSetup.Connection,
                (_, encoder) =>
                {
                    for (var i = 0; i < 16_383; i++)
                        encoder.WriteMessage(
                            Log.MessageType.Id,
                            null,
                            writer => LogCodec.Write(writer, new Log("before"))
                        );
                    encoder.WriteMessage(
                        Add.MessageType.Id,
                        0,
                        writer => AddCodec.Write(writer, new Add(1, 2))
                    );
                    encoder.WriteMessage(
                        Add.MessageType.Id,
                        1,
                        writer => AddCodec.Write(writer, new Add(2, 3))
                    );
                }
            )
        );
        fixture.hub.RunReadyWork();
        var reader = new TestFrames.Reader();
        var frames = driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(slice => slice.Frames)
            .ToList();
        Assert.StartsWith("Failure(id 1, Overload", frames[0]);
        if (mark != null)
        {
            Assert.Empty(fixture.handlers.Events);
            Assert.Single(frames);
            transport.Order.Release(mark);
            fixture.hub.RunReadyWork();
        }
        Assert.Null(channel.CloseReason);
        Assert.Equal(16_384, fixture.handlers.Events.Count);
        Assert.Equal("add", fixture.handlers.Events[^1]);
        transport.Receive(FragmentOrderSetup.EncodeLogs(1, "after"));
        fixture.hub.RunReadyWork();
        Assert.Equal("after", fixture.handlers.Events[^1]);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_close_on_the_first_excess_notification_without_read_control(
        bool behindFragment
    )
    {
        var fixture = new FragmentOrderSetup();
        var transport = new Transport(fixture.hub, new MemoryDriver());
        var channel = fixture.Open(transport);
        var mark = behindFragment ? transport.Order.Reserve() : null;
        transport.Receive(FragmentOrderSetup.EncodeLogs(16_385, "excess"));
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        if (mark != null)
            transport.Order.Release(mark);
        fixture.hub.RunReadyWork();
        Assert.Empty(fixture.handlers.Events);
    }
}
