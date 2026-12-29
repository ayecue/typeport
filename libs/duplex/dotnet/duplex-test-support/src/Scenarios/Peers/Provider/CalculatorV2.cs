using System.Text.Json.Nodes;
using CalcV1 = Typeport.Duplex.TestSupport.Calculator.Provider;
using CalcV2 = Typeport.Duplex.TestSupport.Calculator.V2.Provider;

namespace Typeport.Duplex.TestSupport;

public sealed class CalculatorMigration1Impl : CalcV2.CalculationMigration1
{
    public override CalcV2.Add MigrateAdd(CalcV1.Add message) =>
        new CalcV2.Add(new[] { message.A, message.B });
}

internal sealed class CalculatorV2Peer(CalcV2.CalculatorChannel channel) : ScenarioPeer(channel)
{
    public override Message CreateNotification(string name, JsonNode? fields) =>
        name == "Progress"
            ? new CalcV2.Progress(
                Enum.Parse<CalcV2.Phase>((string)fields!["phase"]!),
                null,
                [],
                new Dictionary<string, uint>(),
                default,
                fields["eta"]?.GetValue<double>()
            )
            : base.CreateNotification(name, fields);

    public override ScenarioCall StartCall(ScenarioOwner owner, string name, JsonNode? fields) =>
        name == "Confirm"
            ? new UnaryCall<bool>(
                cancellation =>
                    channel.ConfirmAsync(
                        new CalcV2.Confirm((string)fields!["question"]!),
                        cancellation
                    ),
                confirmation => ScenarioOutcome.DescribeResponse(confirmation)
            )
            : base.StartCall(owner, name, fields);
}

internal sealed class CalculatorV2ScenarioRouter(
    ScenarioSettings settings,
    JsonArray receivedMessages
) : CalcV2.CalculatorRouter
{
    public override void HandleLog(CalcV2.Log message)
    {
        if (settings.Handles("Log"))
        {
            receivedMessages.Add(
                new JsonObject { ["Log"] = new JsonObject { ["text"] = message.Text } }
            );
        }
    }

    public override ValueTask<long> HandleAdd(CalcV2.Add message, IRequestContext<long> context) =>
        settings.Handles("Add")
            ? new(message.Terms.Aggregate(0L, (acc, term) => acc + term))
            : base.HandleAdd(message, context);

    public override ValueTask<CallResult<CalcV2.Quotient, CalcV2.DivisionFailure>> HandleDivide(
        CalcV2.Divide message,
        IRequestContext<CallResult<CalcV2.Quotient, CalcV2.DivisionFailure>> context
    ) => settings.Handles("Divide") ? new(Divide(message)) : base.HandleDivide(message, context);

    public override ValueTask<ulong> HandleCount(
        CalcV2.Count message,
        IRequestContext<ulong> context,
        IResponseWriter<CalcV2.Phase, uint> writer
    ) =>
        settings.Handles("Count")
            ? CountAsync(message.To, writer)
            : base.HandleCount(message, context, writer);

    public override ValueTask<long> HandleSum(
        CalcV2.Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    ) => settings.Handles("Sum") ? SumAsync(reader) : base.HandleSum(message, context, reader);

    private static CallResult<CalcV2.Quotient, CalcV2.DivisionFailure> Divide(CalcV2.Divide message)
    {
        if (message.Divisor == 0)
            return CallResult<CalcV2.Quotient, CalcV2.DivisionFailure>.Fail(
                CalcV2.DivisionFailure.ByZero
            );
        var (value, remainder) = Math.DivRem(message.Dividend, message.Divisor);
        return CallResult<CalcV2.Quotient, CalcV2.DivisionFailure>.CreateSuccess(
            remainder == 0
                ? new CalcV2.Quotient.Exact(value)
                : new CalcV2.Quotient.WithRemainder(value, remainder)
        );
    }

    private static async ValueTask<ulong> CountAsync(
        uint end,
        IResponseWriter<CalcV2.Phase, uint> writer
    )
    {
        try
        {
            await writer.StartAsync(CalcV2.Phase.Active);
            var sum = 0ul;
            for (var number = 1u; number <= end; number++)
            {
                await writer.WriteAsync(number);
                sum += number;
            }
            return sum;
        }
        finally
        {
            ScenarioOwner.Leave();
        }
    }

    private static async ValueTask<long> SumAsync(IStreamReader<long, Unit> reader)
    {
        try
        {
            var sum = 0L;
            for (
                var term = await reader.ReadAsync();
                term.HasValue;
                term = await reader.ReadAsync()
            )
            {
                sum += term.Value;
            }
            return sum;
        }
        finally
        {
            ScenarioOwner.Leave();
        }
    }
}
