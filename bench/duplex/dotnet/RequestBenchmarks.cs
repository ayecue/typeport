using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Duplex.TestSupport;
using ServiceSide = Typeport.Duplex.TestSupport.Calculator.Provider;
using UserSide = Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Bench;

/// <summary>Request/response exchanges over an in-memory hub pair.</summary>
[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class RequestBenchmarks
{
    private const int BatchCount = 100;
    private static readonly UserSide.Add Addition = new(1, 2);

    private readonly Hub hub = new(() => 0);
    private readonly LinkDriver clientDriver = new();
    private readonly LinkDriver providerDriver = new();
    private PreparedTransport clientOwner = null!;
    private PreparedTransport providerOwner = null!;
    private UserSide.UserChannel user = null!;
    private ServiceSide.CalculatorChannel calculator = null!;
    private readonly Task<long>[] responses = new Task<long>[BatchCount];
    private readonly Task<CallResult<UserSide.Quotient, UserSide.DivisionFailure>>[] divisions =
        new Task<CallResult<UserSide.Quotient, UserSide.DivisionFailure>>[BatchCount];

    [GlobalSetup]
    public void SetUp()
    {
        clientOwner = Transport.Prepare(hub, clientDriver);
        providerOwner = Transport.Prepare(hub, providerDriver);
        clientDriver.Peer = providerDriver;
        providerDriver.Peer = clientDriver;
        user = new UserSide.UserChannel(
            clientOwner.Transport,
            new UserSide.UserRouter(),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        calculator = new ServiceSide.CalculatorChannel(
            providerOwner.Transport,
            new CalculatorHandler(),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        providerOwner.Start();
        clientOwner.Start();
        Pump();
        RespondOne();
        RespondHundred();
        RespondHundredValidated();
    }

    [GlobalCleanup]
    public void CleanUp()
    {
        clientOwner.Dispose();
        providerOwner.Dispose();
    }

    [Benchmark]
    public long RespondOne()
    {
        var task = user.AddAsync(Addition);
        Pump();
        var sum = task.GetAwaiter().GetResult();
        if (sum != 3)
            throw new InvalidOperationException($"unexpected sum {sum}");
        return sum;
    }

    [Benchmark]
    public long RespondHundred()
    {
        for (var index = 0; index < BatchCount; index++)
        {
            responses[index] = user.AddAsync(Addition);
        }
        Pump();
        var total = 0L;
        for (var index = 0; index < BatchCount; index++)
        {
            total += responses[index].GetAwaiter().GetResult();
        }
        if (total != 3L * BatchCount)
            throw new InvalidOperationException($"unexpected total {total}");
        return total;
    }

    [Benchmark]
    public long RespondHundredValidated()
    {
        for (var index = 0; index < BatchCount; index++)
        {
            divisions[index] = user.DivideAsync(new UserSide.Divide(index + 1, 1, 4));
        }
        Pump();
        var total = 0L;
        for (var index = 0; index < BatchCount; index++)
        {
            var result = divisions[index].GetAwaiter().GetResult();
            if (result.Value is UserSide.Quotient.Exact exact)
                total += exact.Value;
        }
        return total;
    }

    private void Pump()
    {
        do
        {
            hub.RunReadyWork();
        } while (clientDriver.Flush() | providerDriver.Flush());
    }

    private sealed class LinkDriver : TestDriver
    {
        private readonly Queue<byte[]> pending = new();
        public LinkDriver Peer { get; set; } = null!;

        public override Submission Submit(byte[] batch, ulong sequence)
        {
            pending.Enqueue(batch);
            return Submission.Untracked;
        }

        public bool Flush()
        {
            if (pending.Count == 0)
                return false;
            while (pending.Count > 0)
            {
                Peer.Receiver.Receive(pending.Dequeue());
            }
            return true;
        }
    }

    private sealed class CalculatorHandler : ServiceSide.CalculatorRouter
    {
        public override ValueTask<long> HandleAdd(
            ServiceSide.Add message,
            IRequestContext<long> context
        ) => new(message.A + message.B);

        public override ValueTask<
            CallResult<ServiceSide.Quotient, ServiceSide.DivisionFailure>
        > HandleDivide(
            ServiceSide.Divide message,
            IRequestContext<CallResult<ServiceSide.Quotient, ServiceSide.DivisionFailure>> context
        ) =>
            new(
                CallResult<ServiceSide.Quotient, ServiceSide.DivisionFailure>.CreateSuccess(
                    new ServiceSide.Quotient.Exact(message.Dividend / message.Divisor)
                )
            );
    }
}
