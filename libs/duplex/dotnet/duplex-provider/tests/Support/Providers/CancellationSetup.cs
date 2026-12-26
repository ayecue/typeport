using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public abstract class CancellationSetup : DecisionSetup
{
    private protected readonly List<string> names = [];

    public static TheoryData<bool, bool, bool> CreatePayloadSubsets()
    {
        var subsets = new TheoryData<bool, bool, bool>();
        for (var index = 0; index < 8; index++)
            subsets.Add((index & 1) != 0, (index & 2) != 0, (index & 4) != 0);
        return subsets;
    }

    /// <summary>Copies the login protocol with only the selected payloads.</summary>
    private protected static ProtocolDefinition CreateProtocol(
        bool hasOpen = true,
        bool hasAck = true,
        bool hasRefusal = true,
        uint offset = 0
    )
    {
        var source = Login.Definition;
        return new(
            source.Channel,
            source.ChannelId + offset,
            source.Version,
            source.Core,
            source.Versions.ToArray(),
            source.Messages.ToArray(),
            source.Security,
            [],
            handshake: new(
                hasOpen ? Login.OpenPayload : null,
                hasAck ? Login.AckPayload : null,
                hasRefusal ? Login.RefusalPayload : null
            )
        );
    }

    private protected HandshakeChannel CreateChannel(
        PendingRouter router,
        ProtocolDefinition? protocol = null,
        string name = "close"
    )
    {
        var channel = new HandshakeChannel(transport, protocol ?? Login.Definition, router);
        channel.OnClose += reason => names.Add($"{name}:{reason}");
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        return channel;
    }

    private protected static byte[] EncodeOpen(ProtocolDefinition protocol)
    {
        var writer = new BinaryWriter();
        if (protocol.Handshake?.Open != null)
            CredentialsCodec.Write(writer, new Credentials("ada", "t0k"));
        return TestFrames.Encode(
            protocol.ChannelId,
            Role.Client,
            0,
            (_, encoder) =>
                encoder.WriteControl(
                    new Control(FrameKind.Open)
                    {
                        Core = protocol.Core,
                        Protocol = protocol.Version,
                        Fingerprint = protocol.GetVersion(0)!.Fingerprint,
                        Payload = writer.ToArray(),
                    }
                )
        );
    }

    /// <summary>Ends the channel by closing it, closing every channel of the transport or disconnecting.</summary>
    private protected void End(HandshakeChannel channel, string path)
    {
        if (path == "Close")
            channel.Close();
        else if (path == "CloseAll")
            transport.CloseAll(ErrorCode.ClosedChannel);
        else
            transport.Disconnect();
    }

    private protected bool IsAttached(ProtocolDefinition protocol) =>
        transport.Endpoints.Find(protocol.ChannelId, Role.Provider) != null;
}
