using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using Typeport.Duplex.TestSupport.Sensor;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class SchedulingTests
{
    private const int MaxMessagesPerCycle = 1024;
    private const int MaxMessagesPerTurn = 16;

    private readonly List<string> handledTexts = [];
    private readonly Hub hub;
    private long now;

    public SchedulingTests()
    {
        hub = new Hub(() => now);
    }

    [Fact]
    public void Should_yield_to_another_transport_after_one_millisecond()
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
    public void Should_yield_to_another_transport_after_1024_messages()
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
    public void Should_not_let_a_new_batch_skip_a_scheduled_yield()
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
    public void Should_respond_to_a_ping_while_messages_wait()
    {
        var driver = new MemoryDriver();
        var transport = Connect(driver, millisecondsPerMessage: 1);

        transport.Receive(EncodeLogs("a0", "a1"));
        driver.SentBatches.Clear();
        transport.Receive(Encode(encoder => encoder.WriteControl(new Control(FrameKind.Ping))));
        transport.FlushAll();

        Assert.Equal(["a0"], handledTexts);
        Assert.Equal(["Pong"], TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames);
    }

    [Fact]
    public void Should_continue_with_other_transports_after_one_disconnects()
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
    public void Should_run_due_timers_between_tasks()
    {
        var timerTimes = new List<long>();
        var remainingTasks = 100;
        void RunTask()
        {
            now++;
            if (--remainingTasks > 0)
            {
                hub.Post(RunTask);
            }
        }

        hub.Schedule(10, () => timerTimes.Add(now));
        hub.Schedule(20, () => timerTimes.Add(now));
        hub.Post(RunTask);
        hub.RunReadyWork();

        Assert.Equal([10, 20], timerTimes);
    }

    [Fact]
    public void Should_run_due_timers_between_message_cycles()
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
    public void Should_run_tasks_and_other_timers_while_an_interval_is_overdue()
    {
        var events = new List<string>();
        var intervalCount = 0;
        using var interval = hub.ScheduleInterval(
            1,
            () =>
            {
                now += 2;
                if (++intervalCount == 100)
                {
                    throw new InvalidOperationException("overdue interval execution limit reached");
                }
            }
        );

        hub.Schedule(5, () => events.Add("timer"));
        now = 1;
        hub.Post(() => hub.Post(() => events.Add("task")));
        Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork());

        Assert.Equal(["task", "timer"], events);
    }

    [Fact]
    public void Should_run_an_interval_once_after_a_delay_of_several_periods()
    {
        var runTimes = new List<long>();
        using var interval = hub.ScheduleInterval(10, () => runTimes.Add(now));

        now = 55;
        hub.RunReadyWork();
        now = 64;
        hub.RunReadyWork();
        now = 65;
        hub.RunReadyWork();

        Assert.Equal([55, 65], runTimes);
    }

    [Fact]
    public void Should_continue_after_a_handler_throws()
    {
        var transport = Connect(
            new Handler(text =>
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
    public void Should_handle_messages_behind_a_fragment_once_its_channel_closes()
    {
        var transport = new Transport(hub, new MemoryDriver());
        var options = new ChannelOptions { WithoutHealthCheck = true };
        var calculator = new CalculatorChannel(transport, new LogRecorder(handledTexts), options);
        _ = new StationChannel(transport, new SilenceRecorder(handledTexts), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, TestSupport.Sensor.Sensor.Definition);
        var log = EncodeFrame(encoder => WriteLog(encoder, "incomplete"));

        transport.Receive(EncodeFragment(log, 0, FirstFragmentLength));
        transport.Receive(EncodeSilence());
        calculator.Close();
        hub.RunReadyWork();

        Assert.Equal(["silence"], handledTexts);
    }

    private Transport Connect(long millisecondsPerMessage = 0) =>
        Connect(new MemoryDriver(), millisecondsPerMessage);

    private Transport Connect(MemoryDriver driver, long millisecondsPerMessage) =>
        Connect(
            new Handler(text =>
            {
                handledTexts.Add(text);
                now += millisecondsPerMessage;
            }),
            driver
        );

    private Transport Connect(CalculatorRouter router, MemoryDriver? driver = null)
    {
        var transport = new Transport(hub, driver ?? new MemoryDriver());
        _ = new CalculatorChannel(
            transport,
            router,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        return transport;
    }

    private static byte[] EncodeLogs(params string[] texts) =>
        Encode(encoder =>
        {
            foreach (var text in texts)
            {
                WriteLog(encoder, text);
            }
        });

    private static byte[] Encode(Action<FrameEncoder> write) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            Connection,
            (_, encoder) => write(encoder)
        );

    private static void WriteLog(FrameEncoder encoder, string text) =>
        encoder.WriteMessage(
            Log.MessageType.Id,
            null,
            writer => LogCodec.Write(writer, new Log(text))
        );

    private sealed class Handler(Action<string> handle) : CalculatorRouter
    {
        public override void HandleLog(Log message) => handle(message.Text);
    }
}
