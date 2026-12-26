using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Sensor.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentTests : FragmentTransport
{
    [Fact]
    public void should_preserve_the_new_session_fragment()
    {
        var names = new List<string>();
        var channel = CreateChannel(transport, names);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("next"))
            )
        );
        var start = EncodeFragment(log, 0, FirstFragmentLength);
        transport.Receive(start);
        channel.OnEnd += _ =>
        {
            Open(transport, Calculation.Definition);
            transport.Receive(start);
        };
        transport.Receive(EncodeClose(Connection));
        transport.Receive(EncodeFragment(log, FirstFragmentLength, log.Length));
        hub.RunReadyWork();
        Assert.Equal(["next"], names);
    }

    [Fact]
    public void should_release_only_the_first_session_mark()
    {
        var names = new List<string>();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(transport, new LogRecorder(names), options);
        _ = new TrackerChannel(transport, new EventRecorder(names), options);
        _ = new StationChannel(transport, new SilenceRecorder(names), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, Tracking.Definition);
        Open(transport, TestSupport.Sensor.Provider.Sensor.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("first"))
            )
        );
        var update = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Event.MessageType.Id,
                null,
                writer => EventCodec.Write(writer, new Event("second"))
            )
        );
        transport.Receive(EncodeFragment(log, 0, FirstFragmentLength));
        transport.Receive(EncodeSilence());
        transport.Receive(EncodeUpdate(update, 0, FirstFragmentLength));
        transport.Receive(EncodeSilence());
        transport.Receive(EncodeUpdate(update, FirstFragmentLength, update.Length));
        Assert.Empty(names);

        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                Connection,
                (_, encoder) =>
                    encoder.WriteControl(
                        new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel }
                    )
            )
        );
        Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        Assert.Equal(["silence", "second", "silence"], names);
    }

    [Fact]
    public void should_ignore_fragments_from_another_connection()
    {
        var names = new List<string>();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(transport, new LogRecorder(names), options);
        _ = new StationChannel(transport, new SilenceRecorder(names), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, TestSupport.Sensor.Provider.Sensor.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("old connection"))
            )
        );
        transport.Receive(EncodeFragment(log, 0, FirstFragmentLength, Connection + 1));
        transport.Receive(EncodeFragment(log, 0, FirstFragmentLength, 0));
        transport.Receive(EncodeSilence());
        Assert.Equal(["silence"], names);
    }

    [Fact]
    public void should_handle_a_notification_of_another_channel_after_one_in_fragments_sent_before_it()
    {
        var names = new List<string>();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(transport, new LogRecorder(names), options);
        _ = new StationChannel(transport, new SilenceRecorder(names), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, TestSupport.Sensor.Provider.Sensor.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("sent before the silence"))
            )
        );

        transport.Receive(EncodeFragment(log, 0, FirstFragmentLength));
        var open = EncodeFrame(encoder =>
            encoder.WriteControl(FragmentSetup.CreateOpen(Calculation.Definition))
        );
        transport.Receive(EncodeFragment(open, 0, FirstFragmentLength, 0));
        transport.Receive(EncodeFragment(open, FirstFragmentLength, open.Length, 0));
        transport.Receive(EncodeSilence());
        var beforeLastFragment = names.ToList();
        transport.Receive(EncodeFragment(log, FirstFragmentLength, log.Length));

        Assert.Empty(beforeLastFragment);
        Assert.Equal(["log", "silence"], names);
    }
}
