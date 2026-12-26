using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class UserPeer(UserChannel channel) : ScenarioPeer(channel)
{
    public override Message CreateNotification(string name, JsonNode? fields) =>
        name switch
        {
            "Log" => new Log((string)fields!["text"]!),
            "Reset" => new Reset(),
            _ => base.CreateNotification(name, fields),
        };

    public override ScenarioCall StartCall(ScenarioOwner owner, string name, JsonNode? fields)
    {
        switch (name)
        {
            case "Add":
                var add = new Add(fields!["a"]!.GetValue<long>(), fields["b"]!.GetValue<long>());
                return new UnaryCall<long>(
                    cancellation => channel.AddAsync(add, cancellation),
                    sum => ScenarioOutcome.DescribeResponse(sum)
                );
            case "Divide":
                var divide = new Divide(
                    fields!["dividend"]!.GetValue<long>(),
                    fields["divisor"]!.GetValue<long>(),
                    fields["precision"]?.GetValue<byte>()
                );
                return new UnaryCall<CallResult<Quotient, DivisionFailure>>(
                    cancellation => channel.DivideAsync(divide, cancellation),
                    DescribeDivision
                );
            case "Count":
                var count = new Count(fields!["to"]!.GetValue<uint>());
                return new CountCall(owner, channel.Count(count));
            case "Sum":
                return new SumCall(owner, channel.Sum(new Sum()));
            default:
                return base.StartCall(owner, name, fields);
        }
    }

    private static JsonNode DescribeDivision(CallResult<Quotient, DivisionFailure> result) =>
        result.IsFailure
            ? ScenarioOutcome.DescribeFailure(result.Failure)
            : ScenarioOutcome.DescribeResponse(DescribeQuotient(result.Value));

    private static JsonObject DescribeQuotient(Quotient quotient) =>
        quotient switch
        {
            Quotient.Exact exact => new JsonObject
            {
                ["Exact"] = new JsonObject { ["value"] = exact.Value },
            },
            Quotient.WithRemainder division => new JsonObject
            {
                ["WithRemainder"] = new JsonObject
                {
                    ["value"] = division.Value,
                    ["remainder"] = division.Remainder,
                },
            },
            _ => throw new NotSupportedException($"no quotient {quotient}"),
        };
}
