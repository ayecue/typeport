using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioRunner(ScenarioOwner owner, ScenarioConnection connection)
{
    private readonly ScenarioVerifier verifier = new(connection);
    private readonly Dictionary<string, ScenarioCall> calls = [];
    private readonly Dictionary<string, ScenarioCall> droppedCalls = [];

    private ScenarioPeer Peer => connection.Local.Peer;

    private DuplexChannel Channel => Peer.Channel;

    public void Run(JsonObject step)
    {
        switch (step.First().Key)
        {
            case "expect":
                Expect(step["expect"]!.AsObject());
                break;
            case "receive":
                connection.Receive(step["receive"]!.AsObject(), connection.Settings.RemoteRole);
                break;
            case "send" when step["as"] is JsonNode name:
                var (request, fields) = step["send"]!.AsObject().Single();
                calls[(string)name!] = Peer.StartCall(owner, request, fields);
                break;
            case "send":
                Notify(step["send"]!.AsObject(), step["fails"]);
                break;
            case "take":
                GetCall<CountCall>(step["of"]!).Take(step["take"]!.GetValue<int>());
                break;
            case "drop":
                Drop((string)step["drop"]!);
                break;
            case "item":
                GetCall<SumCall>(step["into"]!).WriteTerm(step["item"]!["Sum"]!.GetValue<long>());
                break;
            case "end":
                GetCall<SumCall>(step["end"]!).Finish();
                break;
            case "check":
                for (var check = 0; check < step["check"]!.GetValue<int>(); check++)
                {
                    Channel.RunHealthCheck();
                }
                break;
            case "wait":
                owner.Advance(step["wait"]!.GetValue<long>());
                break;
            case "close":
                Channel.Close(Enum.Parse<ErrorCode>((string)step["close"]!));
                break;
            case "forge":
                (
                    connection.Remote ?? throw new InvalidOperationException("no remote to forge")
                ).ForgeNext();
                break;
            case "disconnect":
                connection.Local.Transport.Disconnect();
                break;
            default:
                throw new NotSupportedException("no step the C# runner takes");
        }
    }

    private T GetCall<T>(JsonNode name)
        where T : ScenarioCall => (T)calls[(string)name!];

    private void Drop(string name)
    {
        calls.Remove(name, out var call);
        droppedCalls.Add(name, call!);
        call!.Cancel();
    }

    private void Notify(JsonObject message, JsonNode? failureSpec)
    {
        var (name, fields) = message.Single();
        JsonNode? outcome = null;
        try
        {
            Channel.Send(Peer.CreateNotification(name, fields));
        }
        catch (ChannelException error)
        {
            outcome = ScenarioOutcome.DescribeError(error);
        }
        var expectation = new ScenarioExpectation(
            new JsonObject { ["fails"] = failureSpec?.DeepClone() }
        );
        expectation.Compare("fails", () => outcome);
        expectation.Finish();
    }

    private void Expect(JsonObject expectation)
    {
        owner.RunReadyWork();
        connection.Remote?.Relay(connection.Local);
        VerifyDroppedCalls();
        verifier.Verify(expectation, calls);
    }

    private void VerifyDroppedCalls()
    {
        foreach (var (name, call) in droppedCalls)
        {
            if (!call.IsCancelled)
            {
                throw new InvalidOperationException($"`{name}` wasn't cancelled");
            }
        }
        droppedCalls.Clear();
    }
}
