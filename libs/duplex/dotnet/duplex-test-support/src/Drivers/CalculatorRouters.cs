using CalcClient = Typeport.Duplex.TestSupport.Calculator.Client;
using CalcProvider = Typeport.Duplex.TestSupport.Calculator.Provider;
using CalcV2Provider = Typeport.Duplex.TestSupport.Calculator.V2.Provider;
using LoginProvider = Typeport.Duplex.TestSupport.Login.Provider;
using TrackingProvider = Typeport.Duplex.TestSupport.Tracking.Provider;
using VaultProvider = Typeport.Duplex.TestSupport.Vault.Provider;

namespace Typeport.Duplex.TestSupport.Drivers;

public sealed class DivisionRouter : CalcProvider.CalculatorRouter
{
    public CalcProvider.CalculatorChannel? Channel { get; set; }

    public override void HandleLog(CalcProvider.Log message) { }

    public override ValueTask<long> HandleAdd(
        CalcProvider.Add message,
        IRequestContext<long> context
    ) => ValueTask.FromResult(message.A + message.B);

    public override async ValueTask<
        CallResult<CalcProvider.Quotient, CalcProvider.DivisionFailure>
    > HandleDivide(
        CalcProvider.Divide message,
        IRequestContext<CallResult<CalcProvider.Quotient, CalcProvider.DivisionFailure>> context
    )
    {
        if (message.Divisor == 0)
            return CallResult<CalcProvider.Quotient, CalcProvider.DivisionFailure>.Fail(
                CalcProvider.DivisionFailure.ByZero
            );

        var question = FormattableString.Invariant(
            $"divide {message.Dividend} by {message.Divisor}?"
        );
        if (!await Channel!.ConfirmAsync(new CalcProvider.Confirm(question), context.Cancellation))
            return CallResult<CalcProvider.Quotient, CalcProvider.DivisionFailure>.Fail(
                CalcProvider.DivisionFailure.Refusal
            );

        var (value, remainder) = Math.DivRem(message.Dividend, message.Divisor);
        return CallResult<CalcProvider.Quotient, CalcProvider.DivisionFailure>.CreateSuccess(
            new CalcProvider.Quotient.WithRemainder(value, remainder)
        );
    }

    public override async ValueTask<ulong> HandleCount(
        CalcProvider.Count message,
        IRequestContext<ulong> context,
        IResponseWriter<CalcProvider.Phase, uint> writer
    )
    {
        await writer.StartAsync(CalcProvider.Phase.Active);
        ulong total = 0;
        for (uint number = 1; number <= message.To; number++)
        {
            await writer.WriteAsync(number);
            total += number;
        }
        return total;
    }

    public override async ValueTask<long> HandleSum(
        CalcProvider.Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    )
    {
        long total = 0;
        while (true)
        {
            var item = await reader.ReadAsync();
            if (!item.HasValue)
                return total;
            total += item.Value;
        }
    }
}

public sealed class DivisionV2Router : CalcV2Provider.CalculatorRouter
{
    public CalcV2Provider.CalculatorChannel? Channel { get; set; }

    public override void HandleLog(CalcV2Provider.Log message) { }

    public override ValueTask<long> HandleAdd(
        CalcV2Provider.Add message,
        IRequestContext<long> context
    ) => ValueTask.FromResult(message.Terms.Aggregate(0L, (acc, term) => acc + term));

    public override async ValueTask<
        CallResult<CalcV2Provider.Quotient, CalcV2Provider.DivisionFailure>
    > HandleDivide(
        CalcV2Provider.Divide message,
        IRequestContext<CallResult<CalcV2Provider.Quotient, CalcV2Provider.DivisionFailure>> context
    )
    {
        if (message.Divisor == 0)
            return CallResult<CalcV2Provider.Quotient, CalcV2Provider.DivisionFailure>.Fail(
                CalcV2Provider.DivisionFailure.ByZero
            );

        var question = FormattableString.Invariant(
            $"divide {message.Dividend} by {message.Divisor}?"
        );
        if (
            !await Channel!.ConfirmAsync(new CalcV2Provider.Confirm(question), context.Cancellation)
        )
            return CallResult<CalcV2Provider.Quotient, CalcV2Provider.DivisionFailure>.Fail(
                CalcV2Provider.DivisionFailure.Refusal
            );

        var (value, remainder) = Math.DivRem(message.Dividend, message.Divisor);
        return CallResult<CalcV2Provider.Quotient, CalcV2Provider.DivisionFailure>.CreateSuccess(
            new CalcV2Provider.Quotient.WithRemainder(value, remainder)
        );
    }

    public override async ValueTask<ulong> HandleCount(
        CalcV2Provider.Count message,
        IRequestContext<ulong> context,
        IResponseWriter<CalcV2Provider.Phase, uint> writer
    )
    {
        await writer.StartAsync(CalcV2Provider.Phase.Active);
        ulong total = 0;
        for (uint number = 1; number <= message.To; number++)
        {
            await writer.WriteAsync(number);
            total += number;
        }
        return total;
    }

    public override async ValueTask<long> HandleSum(
        CalcV2Provider.Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    )
    {
        long total = 0;
        while (true)
        {
            var item = await reader.ReadAsync();
            if (!item.HasValue)
                return total;
            total += item.Value;
        }
    }
}

public sealed class ConfirmationPolicy(string approvedPrefix = "") : CalcClient.UserRouter
{
    private readonly List<string> observed = [];

    public IReadOnlyList<string> Observed => observed;

    public override ValueTask<bool> HandleConfirm(
        CalcClient.Confirm message,
        IRequestContext<bool> context
    )
    {
        observed.Add(message.Question);
        var approved =
            approvedPrefix.Length == 0
            || message.Question.StartsWith(approvedPrefix, StringComparison.Ordinal);
        return ValueTask.FromResult(approved);
    }
}

public sealed class LoginDirectoryRouter : LoginProvider.ServiceRouter
{
    public override ValueTask<
        HandshakeDecision<LoginProvider.Session, LoginProvider.Denial>
    > HandleHandshake(LoginProvider.Credentials open, CancellationToken cancellation) =>
        ValueTask.FromResult(
            (open.User, open.Token) switch
            {
                ("ada", "t0k") => HandshakeDecision<
                    LoginProvider.Session,
                    LoginProvider.Denial
                >.Accept(new LoginProvider.Session($"hello, {open.User}")),
                ("ada", _) => HandshakeDecision<LoginProvider.Session, LoginProvider.Denial>.Refuse(
                    LoginProvider.Denial.WrongToken
                ),
                _ => HandshakeDecision<LoginProvider.Session, LoginProvider.Denial>.Refuse(
                    LoginProvider.Denial.UnknownUser
                ),
            }
        );

    public override ValueTask<string> HandleWhoami(
        LoginProvider.Whoami message,
        IRequestContext<string> context
    ) => ValueTask.FromResult("ada");
}

public sealed class VaultKeeperRouter : VaultProvider.KeeperRouter
{
    public override ValueTask<string> HandleReveal(
        VaultProvider.Reveal message,
        IRequestContext<string> context
    ) => ValueTask.FromResult($"the {message.Name}");
}

public sealed class EchoTrackerRouter : TrackingProvider.TrackerRouter
{
    public override void HandleEvent(TrackingProvider.Event message) { }

    public override void HandlePosition(TrackingProvider.Position message) { }

    public override ValueTask<uint> HandleEcho(
        TrackingProvider.Echo message,
        IRequestContext<uint> context
    ) => ValueTask.FromResult(message.Value);
}
