using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Exchange;

internal sealed class Handlers : CalculatorRouter
{
    public List<string> Events { get; } = [];
    public Func<IRequestContext<long>, ValueTask<long>>? OnAdd { get; set; }
    public Func<IStreamReader<long, Unit>, ValueTask<long>>? OnSum { get; set; }
    public Func<IResponseWriter<Phase, uint>, ValueTask<ulong>>? OnCount { get; set; }

    public override void HandleLog(Log message) => Events.Add(message.Text);

    public override ValueTask<long> HandleAdd(Add message, IRequestContext<long> context)
    {
        Events.Add("add");
        return OnAdd?.Invoke(context) ?? new ValueTask<long>(message.A + message.B);
    }

    public override ValueTask<CallResult<Quotient, DivisionFailure>> HandleDivide(
        Divide message,
        IRequestContext<CallResult<Quotient, DivisionFailure>> context
    ) => new(CallResult<Quotient, DivisionFailure>.Fail(DivisionFailure.ByZero));

    public override async ValueTask<ulong> HandleCount(
        Count message,
        IRequestContext<ulong> context,
        IResponseWriter<Phase, uint> writer
    )
    {
        if (OnCount != null)
            return await OnCount(writer).ConfigureAwait(false);
        await writer.StartAsync(Phase.Active).ConfigureAwait(false);
        ulong sum = 0;
        for (var item = 1u; item <= message.To; item++)
        {
            await writer.WriteAsync(item).ConfigureAwait(false);
            sum += item;
        }
        return sum;
    }

    public override async ValueTask<long> HandleSum(
        Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    )
    {
        if (OnSum != null)
            return await OnSum(reader).ConfigureAwait(false);
        long sum = 0;
        while (await reader.ReadAsync().ConfigureAwait(false) is { HasValue: true } item)
            sum += item.Value;
        return sum;
    }
}
