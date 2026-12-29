using System.Text.Json.Nodes;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioSettings
{
    private static readonly HashSet<string> SupportedKeys =
    [
        "$schema",
        "description",
        "requires",
        "steps",
        "peer",
        "protocol",
        "connected",
        "neighbour",
        "open",
        "security",
        "unhandled",
        "unvalidated",
        "streamWindow",
        "healthCheck",
        "limits",
        "major",
        "migrates",
    ];

    private readonly JsonObject file;
    private readonly HashSet<string> unhandledNames;
    private readonly IChannelObserverFactory? observer;

    public ScenarioSettings(JsonObject file, IChannelObserverFactory? observer = null)
    {
        if (file.Select(entry => entry.Key).FirstOrDefault(IsUnsupported) is { } key)
        {
            throw new NotSupportedException($"the C# runner supports no {key}");
        }
        this.file = file;
        this.observer = observer;
        unhandledNames =
            file["unhandled"]?.AsArray().Select(name => (string)name!).ToHashSet() ?? [];
        Role = Enum.Parse<Role>((string)file["peer"]!, ignoreCase: true);
        Protocol = ScenarioProtocol.Find((string?)file["protocol"] ?? "calculator");
    }

    public Role Role { get; }

    public Role RemoteRole => Role == Role.Client ? Role.Provider : Role.Client;

    public ScenarioProtocol Protocol { get; }

    public bool IsConnected => HasFlag("connected");

    public bool HasNeighbour => HasFlag("neighbour");

    public JsonObject? Open => file["open"]?.AsObject();

    public JsonObject? Security => file["security"]?.AsObject();

    public ushort Major => file["major"]?.GetValue<ushort>() ?? 1;

    public bool Migrates => file["migrates"]?.GetValue<bool>() != false;

    public bool Handles(string name) => !unhandledNames.Contains(name);

    public ChannelOptions CreateOptions()
    {
        var options = new ChannelOptions
        {
            Observer = observer,
            SkipValidation = HasFlag("unvalidated"),
            StreamWindow = file["streamWindow"]?.GetValue<uint>(),
        };
        if (HasFlag("healthCheck"))
        {
            options.HealthCheck = HealthCheck.Default;
        }
        else
        {
            options.WithoutHealthCheck = true;
        }
        foreach (var (name, limit) in file["limits"]?.AsObject() ?? [])
        {
            ApplyLimit(options, name, limit!.GetValue<int>());
        }
        return options;
    }

    private static void ApplyLimit(ChannelOptions options, string name, int limit)
    {
        switch (name)
        {
            case "message":
                options.MaxMessage = limit;
                break;
            case "queued":
                options.MaxQueue = limit;
                break;
            case "pending":
                options.MaxPending = limit;
                break;
            case "responding":
                options.MaxActive = limit;
                break;
            case "waiting":
                options.MaxIncoming = limit;
                break;
            default:
                throw new NotSupportedException($"no limit {name}");
        }
    }

    private static bool IsUnsupported(string key) => !SupportedKeys.Contains(key);

    private bool HasFlag(string name) => file[name]?.GetValue<bool>() == true;
}
