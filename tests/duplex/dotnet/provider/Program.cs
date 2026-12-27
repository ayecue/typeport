using Typeport.Duplex;
using Typeport.Duplex.Provider.Driver.Worker;
using Typeport.Duplex.TestSupport.Calculator.Provider;

var hub = new Hub();
var thread = hub.Start();
hub.Post(() =>
{
    var owner = ProviderWorkerDriver.PrepareStdio(hub);
    var router = new DivisionRouter();
    router.Channel = new CalculatorChannel(owner.Transport, router);
    router.Channel.OnClose += _ =>
    {
        owner.Dispose();
        hub.Stop();
    };
    owner.Start();
});
return thread.Join(TimeSpan.FromSeconds(30)) ? 0 : 1;

sealed class DivisionRouter : CalculatorRouter
{
    public CalculatorChannel? Channel { get; set; }

    public override async ValueTask<CallResult<Quotient, DivisionFailure>> HandleDivide(
        Divide message,
        IRequestContext<CallResult<Quotient, DivisionFailure>> context
    )
    {
        if (message.Divisor == 0)
            return CallResult<Quotient, DivisionFailure>.Fail(DivisionFailure.ByZero);

        var question = FormattableString.Invariant(
            $"divide {message.Dividend} by {message.Divisor}?"
        );
        if (!await Channel!.ConfirmAsync(new Confirm(question), context.Cancellation))
            return CallResult<Quotient, DivisionFailure>.Fail(DivisionFailure.Refusal);

        var (value, remainder) = Math.DivRem(message.Dividend, message.Divisor);
        return CallResult<Quotient, DivisionFailure>.CreateSuccess(
            new Quotient.WithRemainder(value, remainder)
        );
    }
}
