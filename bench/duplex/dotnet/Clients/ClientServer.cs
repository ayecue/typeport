using System.Diagnostics;
using System.Net;
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Bench.Clients;

internal sealed class ClientServer : IDisposable
{
    private readonly Hub hub = new();
    private TcpServer? provider;

    public const string LargeReplyRequest = "reply with a large note";

    private static readonly Dictionary<string, uint> NoCounts = new();
    private static readonly Progress SmallProgress = new(Phase.Active, null, [], NoCounts);
    private static readonly Progress LargeProgress = new(
        Phase.Active,
        null,
        [],
        NoCounts,
        new string('a', 60_000)
    );

    public int Start()
    {
        hub.Start();
        if (ClientTls.IsEnabled)
            return ClientTls.Listen(hub, OpenChannel);

        var endpoint = new IPEndPoint(IPAddress.Loopback, 0);
        provider = new TcpServer(hub, endpoint, OpenChannel, ClientNoise.CreateServer());
        provider.Start();
        return provider.Endpoint.Port;
    }

    public void Dispose()
    {
        try
        {
            provider?.Dispose();
        }
        finally
        {
            // StopAsync also reports failures from callbacks on the hub thread.
            hub.StopAsync(() => { }).WaitAsync(TimeSpan.FromSeconds(10)).GetAwaiter().GetResult();
        }
    }

    public static void Run()
    {
        using var server = new ClientServer();
        Console.WriteLine(server.Start());
        using var process = Process.GetCurrentProcess();
        while (Console.ReadLine() != null)
        {
            process.Refresh();
            Console.WriteLine(
                FormattableString.Invariant(
                    $"{process.TotalProcessorTime.TotalMilliseconds} {process.WorkingSet64} {GC.GetTotalAllocatedBytes()}"
                )
            );
        }
    }

    private static void OpenChannel(Transport transport)
    {
        var responder = new Responder();
        responder.Channel = new CalculatorChannel(
            transport,
            responder,
            new ChannelOptions { WithoutHealthCheck = true }
        );
    }

    private sealed class Responder : CalculatorRouter
    {
        public CalculatorChannel? Channel { get; set; }

        public override void HandleLog(Log message) =>
            Channel!.Send(message.Text == LargeReplyRequest ? LargeProgress : SmallProgress);
    }
}
