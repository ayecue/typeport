using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using Typeport.Duplex.TestSupport.Sensor;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentTests
{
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
        transport.Receive(
            TestFrames.Encode(
                TestSupport.Sensor.Sensor.Definition.ChannelId,
                Role.Client,
                Connection,
                (_, encoder) =>
                    encoder.WriteMessage(
                        Silence.MessageType.Id,
                        null,
                        writer => SilenceCodec.Write(writer, new Silence())
                    )
            )
        );
        var beforeLastFragment = names.ToList();
        transport.Receive(EncodeFragment(log, FirstFragmentLength, log.Length));

        Assert.Empty(beforeLastFragment);
        Assert.Equal(["log", "silence"], names);
    }
}
