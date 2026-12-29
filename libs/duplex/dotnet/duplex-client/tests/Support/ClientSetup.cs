using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal class ClientSetup : TransportSetup
{
    internal const long RetryMilliseconds = 10;
    internal const long FullQueue = 16 << 20;

    internal readonly List<string> events = [];

    internal ClientSetup(TransportOptions? options = null)
        : base(options) { }

    internal UserChannel CreateUser(HealthCheck? healthCheck = null) =>
        Observe(new UserChannel(transport, new UserRouter(), CreateOptions(healthCheck)));

    internal MemberChannel CreateMember(IPayloadCodec? codec = null) =>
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

    internal void Receive(ProtocolDefinition protocol, Control control, uint connection = 0) =>
        transport.Receive(Encode(protocol, control, connection));

    internal static byte[] Encode(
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

    internal static Control CreateAck(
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

    internal static byte[] EncodeSession(string greeting)
    {
        var writer = new BinaryWriter();
        SessionCodec.Write(writer, new Session(greeting));
        return writer.ToArray();
    }

    internal int CountOpens() => driver.ReadFrames().Count(frame => frame.StartsWith("Open("));
}
