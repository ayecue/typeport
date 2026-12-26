using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioConnection
{
    private readonly ScenarioOwner owner;
    private readonly ScenarioPeer? neighbour;
    private readonly TransportOptions? monitoring;

    public ScenarioConnection(
        ScenarioOwner owner,
        ScenarioSettings settings,
        IScenarioSecurity? security,
        TransportOptions? monitoring
    )
    {
        this.owner = owner;
        this.monitoring = monitoring;
        Settings = settings;
        Local = CreateEndpoint(settings.Role, "channel", security);
        if (settings.HasNeighbour)
        {
            neighbour = settings.Protocol.CreatePeer(
                settings.RemoteRole,
                Local.Transport,
                settings,
                Local.ReceivedMessages
            );
        }
        if (settings.Security != null)
        {
            Remote = new ScenarioRemote(
                owner,
                CreateEndpoint(settings.RemoteRole, "remote", security)
            );
        }
    }

    public ScenarioSettings Settings { get; }

    public ScenarioEndpoint Local { get; }

    public ScenarioRemote? Remote { get; }

    public void Start()
    {
        if (Settings.IsConnected)
        {
            owner.RunReadyWork();
            Connect();
        }
        else if (Remote == null)
        {
            // Secure peers start their channels only after Relay exchanges the handshake.
            // Startup and the first synchronous steps share a turn. Flush at the first observation.
            if (!owner.Hub.RunReadyWork(1, TimeSpan.MaxValue))
                throw new InvalidOperationException("missing channel startup");
        }
    }

    public void Receive(JsonObject batch, Role from) =>
        Local.Transport.Receive(ScenarioBatch.Encode(batch, from, Settings.Protocol));

    private void Connect()
    {
        if (Remote != null)
        {
            Remote.Relay(Local);
        }
        else
        {
            Local.ReadBatches();
            ReceiveHandshake(Settings.RemoteRole);
            if (neighbour != null)
            {
                ReceiveHandshake(Settings.Role);
            }
            owner.RunReadyWork();
            Local.ReadBatches();
        }
        if (Local.Peer.Channel.Connection == null || neighbour is { Channel.Connection: null })
        {
            throw new InvalidOperationException("didn't connect");
        }
    }

    private void ReceiveHandshake(Role from)
    {
        var frame =
            from == Role.Provider
                ? new JsonObject
                {
                    ["Ack"] = new JsonObject { ["id"] = 0u, ["connection"] = 1u },
                }
                : new JsonObject { ["Open"] = new JsonObject { ["id"] = 0u } };
        if (Settings.Protocol is LoginProtocol)
        {
            frame.Single().Value!["payload"] =
                from == Role.Provider
                    ? new JsonObject { ["greeting"] = "hello, ada" }
                    : new JsonObject { ["user"] = "ada", ["token"] = "t0k" };
        }
        Receive(new JsonObject { ["connection"] = 0u, ["frames"] = new JsonArray(frame) }, from);
    }

    private ScenarioEndpoint CreateEndpoint(Role role, string end, IScenarioSecurity? security)
    {
        var transportSecurity = Settings.Security is { } ends
            ? (security ?? throw new NotSupportedException("run by the security tests")).Create(
                role,
                ends[end]!.AsObject()
            )
            : null;
        return new ScenarioEndpoint(owner.Hub, role, Settings, transportSecurity, monitoring);
    }
}
