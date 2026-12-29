using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Sensor.Provider;

namespace Typeport.Duplex.Tests;

internal static class SensorSetup
{
    internal static Transport OpenSensor(Hub hub, IDriver driver, List<string> names)
    {
        var transport = new Transport(hub, driver);
        _ = new StationChannel(
            transport,
            new FragmentSetup.SilenceRecorder(names),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Sensor.Definition);
        hub.RunReadyWork();
        return transport;
    }

    internal static byte[] EncodeSilences(int count) =>
        TestFrames.Encode(
            Sensor.Definition.ChannelId,
            Role.Client,
            FragmentSetup.Connection,
            (_, encoder) =>
            {
                for (var index = 0; index < count; index++)
                    encoder.WriteMessage(
                        Silence.MessageType.Id,
                        null,
                        writer => SilenceCodec.Write(writer, new Silence())
                    );
            }
        );
}
