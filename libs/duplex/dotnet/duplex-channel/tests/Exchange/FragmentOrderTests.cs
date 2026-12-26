using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Exchange;

public class FragmentOrderTests : FragmentOrderSetup
{
    [Fact]
    public void should_append_all_released_messages_before_a_pause_can_deliver_more()
    {
        var driver = new ControlledDriver();
        var transport = new Transport(hub, driver);
        Open(transport);
        var frame = FragmentSetup.EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("first"))
            )
        );
        driver.OnPause = () => transport.Receive(EncodeLogs(1, "last"));
        transport.Receive(FragmentSetup.EncodeFragment(frame, 0, 5));
        transport.Receive(EncodeLogs(5000, "earlier"));
        hub.RunReadyWork();
        Assert.Empty(driver.Events);
        Assert.Empty(handlers.Events);

        transport.Receive(FragmentSetup.EncodeFragment(frame, 5, frame.Length));
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
        Assert.Equal(5002, handlers.Events.Count);
        Assert.Equal("first", handlers.Events[0]);
        Assert.Equal("last", handlers.Events[^1]);
        Assert.All(handlers.Events.GetRange(1, 5000), value => Assert.Equal("earlier", value));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_enforce_the_shared_incoming_limit_without_read_control(bool behindFragment)
    {
        var driver = new MemoryDriver();
        var transport = new Transport(hub, driver);
        var channel = Open(transport);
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
        hub.RunReadyWork();
        var reader = new TestFrames.Reader();
        var frames = driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(slice => slice.Frames)
            .ToList();
        Assert.StartsWith("Failure(id 1, Overload", frames[0]);
        if (mark != null)
        {
            Assert.Empty(handlers.Events);
            Assert.Single(frames);
            transport.Order.Release(mark);
            hub.RunReadyWork();
        }
        Assert.Null(channel.CloseReason);
        Assert.Equal(16_384, handlers.Events.Count);
        Assert.Equal("add", handlers.Events[^1]);
        transport.Receive(EncodeLogs(1, "after"));
        hub.RunReadyWork();
        Assert.Equal("after", handlers.Events[^1]);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_close_on_the_first_excess_notification_without_read_control(
        bool behindFragment
    )
    {
        var transport = new Transport(hub, new MemoryDriver());
        var channel = Open(transport);
        var mark = behindFragment ? transport.Order.Reserve() : null;
        transport.Receive(EncodeLogs(16_385, "excess"));
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        if (mark != null)
            transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Empty(handlers.Events);
    }
}
