using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public abstract class ClientSetup : TransportSetup
{
    private protected const long RetryMilliseconds = 10;
    private protected const long FullQueue = 16 << 20;

    private protected readonly List<string> events = [];

    private protected ClientSetup(TransportOptions? options = null)
        : base(options) { }

    private protected UserChannel CreateUser(HealthCheck? healthCheck = null) =>
        Observe(new UserChannel(transport, new UserRouter(), CreateOptions(healthCheck)));

    private protected MemberChannel CreateMember(IPayloadCodec? codec = null) =>
        Observe(
            new MemberChannel(
                transport,
                new Credentials("ada", "t0k"),
                new ChannelOptions
                {
                    WithoutHealthCheck = true,
                    Codec = codec,
                    Observer = ChannelMetricsCollector.Instance,
                }
            )
        );

    private static ChannelOptions CreateOptions(HealthCheck? healthCheck) =>
        new()
        {
            HealthCheck = healthCheck,
            WithoutHealthCheck = healthCheck == null,
            Observer = ChannelMetricsCollector.Instance,
        };

    private T Observe<T>(T channel)
        where T : DuplexChannel
    {
        channel.OnAck += connection => events.Add($"ack:{connection.Connection}");
        channel.OnEnd += reason => events.Add($"end:{reason}");
        channel.OnClose += reason => events.Add($"close:{reason}");
        return channel;
    }

    private protected void Receive(
        ProtocolDefinition protocol,
        Control control,
        uint connection = 0
    ) => transport.Receive(Encode(protocol, control, connection));

    private protected static byte[] Encode(
        ProtocolDefinition protocol,
        Control control,
        uint connection = 0
    ) =>
        TestFrames.Encode(
            protocol.ChannelId,
            Role.Provider,
            connection,
            (_, encoder) => encoder.WriteControl(control)
        );

    private protected static Control CreateAck(
        ProtocolDefinition protocol,
        byte[]? payload = null,
        ushort? minor = null
    )
    {
        var version = new VersionNumber(protocol.Version.Major, minor ?? protocol.Version.Minor);
        return new Control(FrameKind.Ack)
        {
            Connection = 1,
            Core = protocol.Core,
            Protocol = version,
            Fingerprint = protocol.GetVersion(version.Minor)!.Fingerprint,
            Payload = payload ?? [],
        };
    }

    private protected static byte[] EncodeSession(string greeting)
    {
        var writer = new BinaryWriter();
        SessionCodec.Write(writer, new Session(greeting));
        return writer.ToArray();
    }

    private protected int CountOpens() =>
        driver.ReadFrames().Count(frame => frame.StartsWith("Open("));
}
