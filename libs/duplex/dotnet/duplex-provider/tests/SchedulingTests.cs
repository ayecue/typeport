using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Sensor.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class SchedulingTests : SchedulingSetup
{
    [Fact]
    public void should_yield_to_another_transport_after_one_millisecond()
    {
        var first = Connect(millisecondsPerMessage: 1);
        var second = Connect(millisecondsPerMessage: 1);

        first.Receive(EncodeLogs("a0", "a1", "a2"));
        second.Receive(EncodeLogs("b0"));
        var handledInline = handledTexts.ToList();
        hub.RunReadyWork();

        Assert.Equal(["a0"], handledInline);
        Assert.Equal(["a0", "a1", "b0", "a2"], handledTexts);
    }

    [Fact]
    public void should_yield_to_another_transport_after_1024_messages()
    {
        var first = Connect();
        var second = Connect();
        var texts = Enumerable.Range(0, 2048).Select(index => $"a{index}").ToArray();

        first.Receive(EncodeLogs(texts));
        second.Receive(EncodeLogs("b0"));
        var handledInline = handledTexts.Count;
        hub.RunReadyWork();

        Assert.Equal(MaxMessagesPerCycle, handledInline);
        Assert.Equal(MaxMessagesPerCycle + MaxMessagesPerTurn, handledTexts.IndexOf("b0"));
        Assert.Equal(texts, handledTexts.Where(text => text != "b0"));
    }

    [Fact]
    public void should_not_let_a_new_batch_skip_a_scheduled_yield()
    {
        var transport = Connect(millisecondsPerMessage: 1);

        transport.Receive(EncodeLogs("a0", "a1"));
        transport.Receive(EncodeLogs("a2"));
        var handledInline = handledTexts.ToList();
        hub.RunReadyWork();

        Assert.Equal(["a0"], handledInline);
        Assert.Equal(["a0", "a1", "a2"], handledTexts);
    }

    [Fact]
    public void should_respond_to_a_ping_while_messages_wait()
    {
        var driver = new MemoryDriver();
        var transport = Connect(driver, millisecondsPerMessage: 1);

        transport.Receive(EncodeLogs("a0", "a1"));
        driver.SentBatches.Clear();
        transport.Receive(Encode(encoder => encoder.WriteControl(new Control(FrameKind.Ping))));
        transport.Writer.FlushAll();

        Assert.Equal(["a0"], handledTexts);
        Assert.Equal(["Pong"], TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames);
    }

    [Fact]
    public void should_continue_with_other_transports_after_one_disconnects()
    {
        var first = Connect(millisecondsPerMessage: 1);
        var second = Connect(millisecondsPerMessage: 1);

        first.Receive(EncodeLogs("a0", "a1"));
        second.Receive(EncodeLogs("b0"));
        first.Disconnect();
        hub.RunReadyWork();

        Assert.Equal(["a0", "b0"], handledTexts);
    }

    [Fact]
    public void should_run_due_timers_between_message_cycles()
    {
        var transport = Connect(millisecondsPerMessage: 1);
        var handledCount = 0;

        hub.Schedule(10, () => handledCount = handledTexts.Count);
        transport.Receive(
            EncodeLogs(Enumerable.Range(0, 100).Select(index => $"a{index}").ToArray())
        );
        hub.RunReadyWork();

        Assert.Equal(10, handledCount);
        Assert.Equal(100, handledTexts.Count);
    }

    [Fact]
    public void should_continue_after_a_handler_throws()
    {
        var transport = Connect(
            new LogHandler(text =>
            {
                handledTexts.Add(text);
                if (text == "a0")
                {
                    throw new InvalidOperationException(text);
                }
            })
        );

        Assert.Throws<InvalidOperationException>(() => transport.Receive(EncodeLogs("a0", "a1")));
        hub.RunReadyWork();

        Assert.Equal(["a0", "a1"], handledTexts);
    }

    [Fact]
    public void should_handle_messages_behind_a_fragment_once_its_channel_closes()
    {
        var transport = new Transport(hub, new MemoryDriver());
        var options = new ChannelOptions { WithoutHealthCheck = true };
        var calculator = new CalculatorChannel(transport, new LogRecorder(handledTexts), options);
        _ = new StationChannel(transport, new SilenceRecorder(handledTexts), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, TestSupport.Sensor.Provider.Sensor.Definition);
        var log = EncodeFrame(encoder => WriteLog(encoder, "incomplete"));

        transport.Receive(EncodeFragment(log, 0, FirstFragmentLength));
        transport.Receive(EncodeSilence());
        calculator.Close();
        hub.RunReadyWork();

        Assert.Equal(["silence"], handledTexts);
    }
}
