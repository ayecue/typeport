using System.Globalization;
using Typeport.Duplex.Bench.Clients;

switch (args)
{
    case ["clients", ..]:
        var filters = args.Skip(1);
        args =
        [
            "--filter",
            .. filters.DefaultIfEmpty("").Select(filter => $"*ClientBenchmarks*{filter}*"),
            "--job",
            "Short",
        ];
        break;
    case ["serve"]:
        ClientServer.Run();
        return 0;
    case ["serve", var mode]:
        ClientServer.Run(mode);
        return 0;
    case ["load", var port, var workload, var clients, var seconds]:
        var duration = TimeSpan.FromSeconds(double.Parse(seconds, CultureInfo.InvariantCulture));
        Environment.SetEnvironmentVariable("TYPEPORT_BENCH_LOAD", $"{workload}/{clients}/{port}");
        args =
        [
            "--filter",
            "*ClientBenchmarks*",
            "--iterationTime",
            duration.TotalMilliseconds.ToString("F0", CultureInfo.InvariantCulture),
            "--iterationCount",
            "1",
            "--warmupCount",
            "1",
        ];
        break;
}

return BenchmarkCommand.Run(args);
