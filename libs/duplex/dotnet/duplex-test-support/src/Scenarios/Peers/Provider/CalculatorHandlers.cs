using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class CalculatorScenarioRouter(
    ScenarioSettings settings,
    JsonArray receivedMessages
) : CalculatorRouter
{
    public override void HandleLog(Log message)
    {
        if (settings.Handles("Log"))
        {
            receivedMessages.Add(
                new JsonObject { ["Log"] = new JsonObject { ["text"] = message.Text } }
            );
        }
    }

    public override ValueTask<long> HandleAdd(Add message, IRequestContext<long> context) =>
        settings.Handles("Add") ? new(message.A + message.B) : base.HandleAdd(message, context);

    public override ValueTask<CallResult<Quotient, DivisionFailure>> HandleDivide(
        Divide message,
        IRequestContext<CallResult<Quotient, DivisionFailure>> context
    ) => settings.Handles("Divide") ? new(Divide(message)) : base.HandleDivide(message, context);

    public override ValueTask<ulong> HandleCount(
        Count message,
        IRequestContext<ulong> context,
        IResponseWriter<Phase, uint> writer
    ) =>
        settings.Handles("Count")
            ? CountAsync(message.To, writer)
            : base.HandleCount(message, context, writer);

    public override ValueTask<long> HandleSum(
        Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    ) => settings.Handles("Sum") ? SumAsync(reader) : base.HandleSum(message, context, reader);

    private static CallResult<Quotient, DivisionFailure> Divide(Divide message)
    {
        if (message.Divisor == 0)
        {
            return CallResult<Quotient, DivisionFailure>.Fail(DivisionFailure.ByZero);
        }
        var (value, remainder) = Math.DivRem(message.Dividend, message.Divisor);
        return CallResult<Quotient, DivisionFailure>.CreateSuccess(
            remainder == 0
                ? new Quotient.Exact(value)
                : new Quotient.WithRemainder(value, remainder)
        );
    }

    private static async ValueTask<ulong> CountAsync(uint end, IResponseWriter<Phase, uint> writer)
    {
        try
        {
            await writer.StartAsync(Phase.Active);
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
