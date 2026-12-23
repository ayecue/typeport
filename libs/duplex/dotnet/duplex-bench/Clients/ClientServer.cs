using System.Diagnostics;
using System.Net;
using Typeport.Duplex.Driver.Stream;
using Typeport.Duplex.TestSupport.Calculator;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientServer
{
    public const string LargeReplyRequest = "reply with a large note";

    private static readonly Dictionary<string, uint> NoCounts = new();
    private static readonly Progress SmallReply = new(Phase.Active, null, [], NoCounts);
    private static readonly Progress LargeReply = new(
        Phase.Active,
        null,
        [],
        NoCounts,
        new string('a', 60_000)
    );

    public static void Run()
    {
        var hub = new Hub();
        hub.Start();
        var endpoint = new IPEndPoint(IPAddress.Loopback, 0);
        using var provider = new TcpProvider(
            hub,
            endpoint,
            OpenChannel,
            ClientNoise.CreateServer()
        );
        if (ClientTls.IsEnabled)
        {
            Console.WriteLine(ClientTls.Listen(hub, OpenChannel));
        }
        else
        {
            provider.Start();
            Console.WriteLine(provider.Endpoint.Port);
        }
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

    private static void OpenChannel(StreamDriver driver)
    {
        var responder = new Responder();
        responder.Channel = new CalculatorChannel(
            driver.Transport,
            responder,
            new ChannelOptions { WithoutHealthCheck = true }
        );
    }

    private sealed class Responder : CalculatorRouter
    {
        public CalculatorChannel? Channel { get; set; }

        public override void HandleLog(Log message) =>
            Channel!.Send(message.Text == LargeReplyRequest ? LargeReply : SmallReply);
    }
}
