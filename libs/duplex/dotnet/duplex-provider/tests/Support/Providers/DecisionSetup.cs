using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal class DecisionSetup : TransportSetup
{
    internal static readonly HandshakeDecision<Session, Denial> acceptance = HandshakeDecision<
        Session,
        Denial
    >.Accept(new Session("hello"));

    private readonly TestFrames.Reader reader = new();

    internal DecisionSetup(TransportOptions? options = null)
        : base(options) { }

    internal ServiceChannel CreateService(ServiceRouter router, IPayloadCodec? codec = null)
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

    internal static byte[] EncodeOpen(uint id = 0, string? payload = null)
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

    internal static byte[] EncodeControl(Control control, uint connection = 0) =>
        TestFrames.Encode(
            Login.Definition.ChannelId,
            Role.Client,
            connection,
            (_, encoder) => encoder.WriteControl(control)
        );

    internal static string DescribeAck(uint id = 0, string payload = "0568656c6c6f") =>
        $"Ack(id {id}, connection 1, core 2.0, protocol 1.0, fingerprint {Login.Definition.GetVersion(0)!.Fingerprint}, deprecation null, payload {payload})";

    internal static string DescribeRefusal(ErrorCode reason, string payload = "", uint id = 0) =>
        $"Refuse(id {id}, reason {reason}, core {EndpointRegistration.CoreVersion}, protocol 1.0, majors [1], payload {payload})";

    internal List<string> TakeFrames()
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
