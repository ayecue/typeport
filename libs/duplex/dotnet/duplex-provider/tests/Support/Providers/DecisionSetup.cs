using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public abstract class DecisionSetup : TransportSetup
{
    private protected static readonly OpenDecision<Session, Denial> acceptance = OpenDecision<
        Session,
        Denial
    >.Accept(new Session("hello"));

    private readonly TestFrames.Reader reader = new();

    private protected DecisionSetup(TransportOptions? options = null)
        : base(options) { }

    private protected ServiceChannel CreateService(
        ServiceRouter router,
        IPayloadCodec? codec = null
    )
    {
        var channel = new ServiceChannel(
            transport,
            router,
            new ChannelOptions
            {
                WithoutHealthCheck = true,
                Codec = codec,
                Observer = ChannelMetricsCollector.Instance,
            }
        );
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        return channel;
    }

    private protected static byte[] EncodeOpen(uint id = 0, string? payload = null)
    {
        var writer = new BinaryWriter();
        CredentialsCodec.Write(writer, new Credentials("ada", "t0k"));
        return EncodeControl(
            new Control(FrameKind.Open)
            {
                Id = id,
                Core = Login.Definition.Core,
                Protocol = Login.Definition.Version,
                Fingerprint = Login.Definition.GetVersion(0)!.Fingerprint,
                Payload = payload == null ? writer.ToArray() : TestFrames.DecodeHex(payload),
            }
        );
    }

    private protected static byte[] EncodeControl(Control control, uint connection = 0) =>
        TestFrames.Encode(
            Login.Definition.ChannelId,
            Role.Client,
            connection,
            (_, encoder) => encoder.WriteControl(control)
        );

    private protected static string DescribeAck(uint id = 0, string payload = "0568656c6c6f") =>
        $"Ack(id {id}, connection 1, core 1.0, protocol 1.0, fingerprint {Login.Definition.GetVersion(0)!.Fingerprint}, deprecation null, payload {payload})";

    private protected static string DescribeRefusal(
        ErrorCode reason,
        string payload = "",
        uint id = 0
    ) => $"Refuse(id {id}, reason {reason}, core 1.0, protocol 1.0, majors [1], payload {payload})";

    private protected List<string> TakeFrames()
    {
        hub.RunReadyWork();
        var frames = driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(batch => batch.Frames)
            .ToList();
        driver.SentBatches.Clear();
        return frames;
    }
}
