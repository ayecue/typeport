using Typeport.Duplex.Client.Driver.Worker;
using Typeport.Duplex.Provider.Driver.Worker;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Worker.Child;

public static class Program
{
    public static int Main(string[] args)
    {
        if (args[0] == "idle")
        {
            File.WriteAllText(args[1] + ".tmp", Environment.ProcessId.ToString());
            File.Move(args[1] + ".tmp", args[1]);
            using var timeout = new ManualResetEventSlim();
            timeout.Wait(TimeSpan.FromSeconds(15));
            return 1;
        }
        var client = args[0] == "client";
        var hub = new Hub();
        using var owner = client
            ? ClientWorkerDriver.PrepareStandardIO(hub)
            : ProviderWorkerDriver.PrepareStandardIO(hub);
        UserChannel? user = null;
        if (client)
            user = new UserChannel(owner.Transport, new UserRouter());
        else
            _ = new CalculatorChannel(owner.Transport, new Arithmetic());
        owner.Start();
        var result = user?.AddAsync(new TestSupport.Calculator.Client.Add(11, 31));
        if (
            !SpinWait.SpinUntil(
                () =>
                {
                    hub.RunReadyWork();
                    return owner.Transport.EndReason != null || result?.IsCompleted == true;
                },
                TimeSpan.FromSeconds(15)
            )
        )
            return 1;
        return result == null || result.GetAwaiter().GetResult() == 42 ? 0 : 1;
    }

    public sealed class Arithmetic : CalculatorRouter
    {
        public int Calls { get; private set; }

        public override ValueTask<long> HandleAdd(
            TestSupport.Calculator.Provider.Add message,
            IRequestContext<long> context
        )
        {
            Calls++;
            return new(message.A + message.B);
        }
    }
}
