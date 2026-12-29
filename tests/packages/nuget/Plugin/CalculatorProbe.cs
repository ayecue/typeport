#nullable enable
using System;
using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex;
using Typeport.Duplex.Client.Driver.Stream;
using Typeport.Duplex.OpenTelemetry;
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.Security;
using Client = Plugin.Calculator.Client;
using Provider = Plugin.Calculator.Provider;

namespace Plugin;

public sealed class CalculatorProbe
{
    private readonly Hub hub = new();
    private readonly Stopwatch stopwatch = Stopwatch.StartNew();
    private Transport? peerDriver;
    private Provider.CalculatorChannel? calculator;
    private ErrorCode? endReason;

    public static void Run() => new CalculatorProbe().CheckConnection();

    private void CheckConnection()
    {
        var client = new byte[32];
        var server = new byte[32];
        client[0] = 1;
        server[0] = 2;
        using var listener = new TcpServer(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            Accept,
            CreateSecurity(SecurityRole.Responder, server, client)
        );
        listener.Start();
        using var socket = new TcpClient();
        socket.Connect(listener.Endpoint);
        using var driver = ClientStreamDriver.CreateFromTcpClient(socket);
        using var owner = driver.Prepare(
            hub,
            security: CreateSecurity(SecurityRole.Initiator, client, server)
        );
        try
        {
            var user = new Client.UserChannel(owner.Transport, new ConfirmationHandler());
            owner.Start();
            ConsumeUntil(() => user.Connection != null && calculator?.Connection != null);
            CheckCalls(user, calculator!);
            user.Close();
            ConsumeUntil(() => endReason != null);
            if (endReason != ErrorCode.ClosedChannel)
                throw new InvalidOperationException($"Unexpected session end: {endReason}");
            calculator!.Close();
        }
        finally
        {
            listener.Dispose();
            hub.StopAsync(() =>
                {
                    driver.Abort();
                    peerDriver?.Disconnect();
                })
                .GetAwaiter()
                .GetResult();
        }
    }

    private static NoiseSecurity CreateSecurity(SecurityRole role, byte[] identity, byte[] peer) =>
        new(
            role,
            identity,
            NoiseSecurity.CreatePinnedKeyVerifier(NoiseSecurity.DerivePublicKey(peer)),
            signsBatches: true
        );

    private void Accept(Transport transport)
    {
        peerDriver = transport;
        calculator = new Provider.CalculatorChannel(transport, new Arithmetic());
        calculator.OnEnd += reason => endReason = reason;
    }

    private void CheckCalls(Client.UserChannel user, Provider.CalculatorChannel provider)
    {
        // Start both directions before either peer's first request can settle.
        var addition = user.AddAsync(new Client.Add(20, 22));
        var confirmation = provider.ConfirmAsync(new Provider.Confirm("ready?"));
        if (Wait(addition) != 42 || !Wait(confirmation))
            throw new InvalidOperationException("Bidirectional request failed.");

        Activity? span = null;
        using var listener = new ActivityListener
        {
            ShouldListenTo = source => source.Name == "typeport.duplex",
            Sample = (ref ActivityCreationOptions<ActivityContext> _) =>
                ActivitySamplingResult.AllDataAndRecorded,
            ActivityStopped = activity => span = activity,
        };
        ActivitySource.AddActivityListener(listener);
        using var telemetry = new DuplexTelemetry();
        var division = Wait(
            telemetry.TraceRequestAsync(
                "Divide",
                ActivityKind.Client,
                () => user.DivideAsync(new Client.Divide(5, 0))
            )
        );
        if (!division.IsFailure || division.Failure != Client.DivisionFailure.ByZero)
            throw new InvalidOperationException("Missing declared failure.");
        if (
            span
                is not {
                    OperationName: "typeport.duplex.request",
                    Kind: ActivityKind.Client,
                    Status: ActivityStatusCode.Error
                }
            || span.GetTagItem("rpc.method") is not "Divide"
            || span.GetTagItem("error.type") is not "failure"
        )
            throw new InvalidOperationException("Missing trace of the declared failure.");

        using var count = user.Count(new Client.Count(3));
        using var sum = user.Sum(new Client.Sum());
        if (Wait(count.Start) != Client.Phase.Active)
            throw new InvalidOperationException("Unexpected response stream header.");
        for (var number = 1; number <= 3; number++)
        {
            var item = Wait(count.ReadAsync().AsTask());
            if (!item.HasValue || item.Value != number)
                throw new InvalidOperationException("Unexpected response stream item.");
            Wait(sum.Writer.WriteAsync(item.Value).AsTask());
        }
        Wait(sum.Writer.FinishAsync().AsTask());
        if (
            Wait(count.ReadAsync().AsTask()).HasValue
            || Wait(count.Result) != 6
            || Wait(sum.Result) != 6
        )
            throw new InvalidOperationException("Unexpected stream result.");
    }

    private void Wait(Task task)
    {
        ConsumeUntil(() => task.IsCompleted);
        task.GetAwaiter().GetResult();
    }

    private T Wait<T>(Task<T> task)
    {
        ConsumeUntil(() => task.IsCompleted);
        return task.GetAwaiter().GetResult();
    }

    private void ConsumeUntil(Func<bool> ready)
    {
        while (!ready())
        {
            if (stopwatch.Elapsed > TimeSpan.FromSeconds(15))
                throw new TimeoutException(
                    $"Calculator stalled; provider close: {calculator?.CloseReason}"
                );
            hub.RunReadyWork(64, TimeSpan.FromMilliseconds(1));
            if (!ready())
                Thread.Sleep(1);
        }
    }
}
