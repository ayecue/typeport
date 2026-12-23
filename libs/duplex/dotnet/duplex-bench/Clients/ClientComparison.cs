using System.Diagnostics;
using System.Globalization;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientComparison
{
    private const double Seconds = 4;

    private static readonly (string Workload, int Clients)[] Cases =
    [
        ("small", 1),
        ("small", 10),
        ("small", 100),
        ("large", 10),
        ("unread", 10),
    ];

    public static void Run(string[] filters)
    {
        Console.WriteLine(
            $"{"case", -12}{"replies/s", 12}{"p50 ms", 10}{"p99 ms", 10}{"min samples", 11}{"CPU %", 8}{"RSS MiB", 9}{"B/reply", 9}"
        );
        foreach (var (workload, clients) in Cases)
        {
            var name = $"{workload}/{clients}";
            if (filters.Length > 0 && !filters.Any(name.Contains))
            {
                continue;
            }
            using var server = StartProcess("serve");
            var port = server.StandardOutput.ReadLine()!;
            var before = ReadUsage(server);
            var started = Stopwatch.GetTimestamp();
            using var load = StartProcess(
                "load",
                port,
                workload,
                clients.ToString(CultureInfo.InvariantCulture),
                Seconds.ToString(CultureInfo.InvariantCulture)
            );
            var result = ParseNumbers(load.StandardOutput.ReadLine()!);
            var elapsed = Stopwatch.GetElapsedTime(started).TotalMilliseconds;
            var after = ReadUsage(server);
            load.Kill();
            server.Kill();
            // The server also responds during the load's one-second warm-up.
            var replies = result[0] * (Seconds + 1);
            Console.WriteLine(
                FormattableString.Invariant(
                    $"{name, -12}{result[0], 12:F0}{result[1], 10:F3}{result[2], 10:F3}{result[3], 9:F0}{(after[0] - before[0]) / elapsed * 100, 8:F0}{after[1] / (1 << 20), 9:F0}{(after[2] - before[2]) / replies, 9:F0}"
                )
            );
        }
    }

    private static double[] ReadUsage(Process server)
    {
        server.StandardInput.WriteLine();
        return ParseNumbers(server.StandardOutput.ReadLine()!);
    }

    private static double[] ParseNumbers(string line) =>
        line.Split(' ').Select(text => double.Parse(text, CultureInfo.InvariantCulture)).ToArray();

    private static Process StartProcess(params string[] arguments)
    {
        var start = new ProcessStartInfo(Environment.ProcessPath!)
        {
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
        };
        foreach (var argument in arguments)
        {
            start.ArgumentList.Add(argument);
        }
        return Process.Start(start)!;
    }
}
