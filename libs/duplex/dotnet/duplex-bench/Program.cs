using System.Globalization;
using BenchmarkDotNet.Running;
using Typeport.Duplex.Bench.Clients;

switch (args)
{
    case ["clients", .. var filters]:
        ClientComparison.Run(filters);
        break;
    case ["serve"]:
        ClientServer.Run();
        break;
    case ["load", var port, var workload, var clients, var seconds]:
        ClientLoad.Run(
            int.Parse(port),
            workload,
            int.Parse(clients),
            double.Parse(seconds, CultureInfo.InvariantCulture)
        );
        break;
    default:
        BenchmarkSwitcher.FromAssembly(typeof(Program).Assembly).Run(args);
        break;
}
