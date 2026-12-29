using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Sensor.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentTests
{
    [Fact]
    public void should_preserve_the_new_session_fragment()
    {
        var fixture = new FragmentTransport();
        var names = new List<string>();
        var channel = CreateChannel(fixture.transport, names);
        fixture.hub.RunReadyWork();
        Open(fixture.transport, Calculation.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("next"))
            )
        );
        var start = EncodeFragment(log, 0, FirstFragmentLength);
        fixture.transport.Receive(start);
        channel.OnEnd += _ =>
        {
            Open(fixture.transport, Calculation.Definition);
            fixture.transport.Receive(start);
        };
        fixture.transport.Receive(EncodeClose(Connection));
        fixture.transport.Receive(EncodeFragment(log, FirstFragmentLength, log.Length));
        fixture.hub.RunReadyWork();
        Assert.Equal(["next"], names);
    }

    [Fact]
    public void should_release_only_the_first_session_mark()
    {
        var fixture = new FragmentTransport();
        var names = new List<string>();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(fixture.transport, new LogRecorder(names), options);
        _ = new TrackerChannel(fixture.transport, new EventRecorder(names), options);
        _ = new StationChannel(fixture.transport, new SilenceRecorder(names), options);
        fixture.hub.RunReadyWork();
        Open(fixture.transport, Calculation.Definition);
        Open(fixture.transport, Tracking.Definition);
        Open(fixture.transport, TestSupport.Sensor.Provider.Sensor.Definition);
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
        fixture.transport.Receive(EncodeFragment(log, 0, FirstFragmentLength));
        fixture.transport.Receive(EncodeSilence());
        fixture.transport.Receive(EncodeUpdate(update, 0, FirstFragmentLength));
        fixture.transport.Receive(EncodeSilence());
        fixture.transport.Receive(EncodeUpdate(update, FirstFragmentLength, update.Length));
        Assert.Empty(names);

        fixture.transport.Receive(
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
        Open(fixture.transport, Calculation.Definition);
        fixture.hub.RunReadyWork();
        Assert.Equal(["silence", "second", "silence"], names);
    }

    [Fact]
    public void should_ignore_fragments_from_another_connection()
    {
        var fixture = new FragmentTransport();
        var names = new List<string>();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(fixture.transport, new LogRecorder(names), options);
        _ = new StationChannel(fixture.transport, new SilenceRecorder(names), options);
        fixture.hub.RunReadyWork();
        Open(fixture.transport, Calculation.Definition);
        Open(fixture.transport, TestSupport.Sensor.Provider.Sensor.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("old connection"))
            )
        );
        fixture.transport.Receive(EncodeFragment(log, 0, FirstFragmentLength, Connection + 1));
        fixture.transport.Receive(EncodeFragment(log, 0, FirstFragmentLength, 0));
        fixture.transport.Receive(EncodeSilence());
        Assert.Equal(["silence"], names);
    }

    [Fact]
    public void should_handle_a_notification_of_another_channel_after_one_in_fragments_sent_before_it()
    {
        var fixture = new FragmentTransport();
        var names = new List<string>();
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(fixture.transport, new LogRecorder(names), options);
        _ = new StationChannel(fixture.transport, new SilenceRecorder(names), options);
        fixture.hub.RunReadyWork();
        Open(fixture.transport, Calculation.Definition);
        Open(fixture.transport, TestSupport.Sensor.Provider.Sensor.Definition);
        var log = EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("sent before the silence"))
            )
        );

        fixture.transport.Receive(EncodeFragment(log, 0, FirstFragmentLength));
        var open = EncodeFrame(encoder =>
            encoder.WriteControl(FragmentSetup.CreateOpen(Calculation.Definition))
        );
        fixture.transport.Receive(EncodeFragment(open, 0, FirstFragmentLength, 0));
        fixture.transport.Receive(EncodeFragment(open, FirstFragmentLength, open.Length, 0));
        fixture.transport.Receive(EncodeSilence());
        var beforeLastFragment = names.ToList();
        fixture.transport.Receive(EncodeFragment(log, FirstFragmentLength, log.Length));

        Assert.Empty(beforeLastFragment);
        Assert.Equal(["log", "silence"], names);
    }
}
