using System.Threading.Tasks;
using Plugin.Calculator.Provider;
using Typeport.Duplex;

namespace Plugin;

internal sealed class Arithmetic : CalculatorRouter
{
    public override ValueTask<long> HandleAdd(Add message, IRequestContext<long> context) =>
        new(message.A + message.B);

    public override ValueTask<CallResult<Quotient, DivisionFailure>> HandleDivide(
        Divide message,
        IRequestContext<CallResult<Quotient, DivisionFailure>> context
    ) =>
        message.Divisor == 0
            ? new(CallResult<Quotient, DivisionFailure>.Fail(DivisionFailure.ByZero))
            : base.HandleDivide(message, context);

    public override async ValueTask<ulong> HandleCount(
        Count message,
        IRequestContext<ulong> context,
        IResponseWriter<Phase, uint> writer
    )
    {
        await writer.StartAsync(Phase.Active).ConfigureAwait(false);
        ulong sum = 0;
        for (var index = 0u; index < message.To; index++)
        {
            await writer.WriteAsync(index + 1).ConfigureAwait(false);
            sum += index + 1;
        }
        return sum;
    }

    public override async ValueTask<long> HandleSum(
        Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    )
    {
        long sum = 0;
        while (true)
        {
            var item = await reader.ReadAsync().ConfigureAwait(false);
            if (!item.HasValue)
                return sum;
            sum += item.Value;
        }
    }
}
