using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using Typeport.Duplex.TestSupport.Sensor;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentTests
{
    [Fact]
    public void Should_ignore_fragments_from_another_connection()
    {
        var names = new List<string>();
        var hub = new Hub(() => 0);
        var transport = new Transport(hub, new MemoryDriver());
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(transport, new LogRecorder(names), options);
        _ = new StationChannel(transport, new SilenceRecorder(names), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, TestSupport.Sensor.Sensor.Definition);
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
    public void Should_handle_a_notification_of_another_channel_after_one_in_fragments_sent_before_it()
    {
        var names = new List<string>();
        var hub = new Hub(() => 0);
        var transport = new Transport(hub, new MemoryDriver());
        var options = new ChannelOptions { WithoutHealthCheck = true };
        _ = new CalculatorChannel(transport, new LogRecorder(names), options);
        _ = new StationChannel(transport, new SilenceRecorder(names), options);
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        Open(transport, TestSupport.Sensor.Sensor.Definition);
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
