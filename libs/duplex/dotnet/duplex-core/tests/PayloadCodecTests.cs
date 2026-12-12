using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.TestSupport.PayloadCodecSetup;

namespace Typeport.Duplex.Tests;

public class PayloadCodecTests
{
    [Fact]
    public void Should_read_payloads_with_the_codec_of_the_channel()
    {
        var logTexts = new List<string>();
        var transport = ConnectCalculator(new MarkerPayloadCodec(), logTexts);

        transport.Receive(EncodeLog(new MarkerPayloadCodec(), "marked"));

        Assert.Equal(["marked"], logTexts);
    }

    [Fact]
    public void Should_drop_a_payload_another_codec_wrote()
    {
        var logTexts = new List<string>();
        var transport = ConnectCalculator(BinaryPayloadCodec.Instance, logTexts);

        transport.Receive(EncodeLog(new MarkerPayloadCodec(), "marked"));
        transport.Receive(EncodeLog(BinaryPayloadCodec.Instance, "binary"));

        Assert.Equal(["binary"], logTexts);
    }
}
