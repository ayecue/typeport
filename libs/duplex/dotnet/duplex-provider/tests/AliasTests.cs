using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.TestSupport.FixtureSetup;

namespace Typeport.Duplex.Tests;

public class AliasTests
{
    [Fact]
    public void should_read_the_alias_a_batch_of_the_other_cores_announced()
    {
        var logTexts = new List<string>();
        var hub = TransportSetup.CreateHub(() => 0);
        var transport = new Transport(hub, new MemoryDriver());
        _ = new CalculatorChannel(
            transport,
            new Logger(logTexts),
            new ChannelOptions { WithoutHealthCheck = true }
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

        transport.Receive(TestFrames.DecodeHex(Fixtures[NotificationBatch]));
        transport.Receive(TestFrames.DecodeHex(Fixtures[AliasedBatch]));

        Assert.Equal(["adding", "adding"], logTexts);
    }
}
