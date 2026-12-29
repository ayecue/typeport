using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.TestSupport;

internal static class PayloadCodecSetup
{
    public static Transport ConnectCalculator(IPayloadCodec codec, List<string> logTexts)
    {
        var hub = TransportSetup.CreateHub(() => 0);
        var transport = new Transport(hub, new MemoryDriver());
        _ = new CalculatorChannel(
            transport,
            new FixtureSetup.Logger(logTexts),
            new ChannelOptions { WithoutHealthCheck = true, Codec = codec }
        );
        hub.RunReadyWork();
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                0,
                (_, encoder) =>
                    encoder.WriteControl(
                        new Control(FrameKind.Open)
                        {
                            Core = new VersionNumber(2, 0),
                            Protocol = Calculation.Definition.Version,
                            Fingerprint = Calculation
                                .Definition.GetVersion(Calculation.Definition.Version.Minor)!
                                .Fingerprint,
                        }
                    )
            )
        );
        return transport;
    }

    public static byte[] EncodeLog(IPayloadCodec codec, string text) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            1,
            (_, encoder) =>
                encoder.WriteMessage(
                    Log.MessageType.Id,
                    null,
                    writer =>
                        codec.EncodeMessage(
                            Calculation.Binding.GetMessage(Log.MessageType),
                            new Log(text),
                            writer
                        )
                )
        );
}
