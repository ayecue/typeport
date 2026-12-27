using BenchmarkDotNet.Configs;
using BenchmarkDotNet.ConsoleArguments;
using BenchmarkDotNet.ConsoleArguments.ListBenchmarks;
using BenchmarkDotNet.Loggers;
using BenchmarkDotNet.Running;

internal static class BenchmarkCommand
{
    public static int Run(string[] args)
    {
        var runner = BenchmarkSwitcher.FromAssembly(typeof(BenchmarkCommand).Assembly);
        // BenchmarkDotNet returns no summaries for both list requests and invalid filters.
        if (args.Any(arg => arg == "--list" || arg.StartsWith("--list=", StringComparison.Ordinal)))
        {
            var (valid, _, options) = ConfigParser.Parse(
                args,
                ConsoleLogger.Default,
                DefaultConfig.Instance
            );
            if (!valid || options.ListBenchmarkCaseMode == ListBenchmarkCaseMode.Disabled)
                return 1;
            var list = new AccumulationLogger();
            runner.Run(args, DefaultConfig.Instance.AddLogger(list));
            return string.IsNullOrWhiteSpace(list.GetLog()) ? 1 : 0;
        }

        var summaries = runner.Run(args).ToArray();
        if (summaries.Length == 0)
            return args is ["--help"] or ["--version"] ? 0 : 1;
        return summaries.Any(summary =>
            summary.HasCriticalValidationErrors
            || summary.Reports.Length == 0
            || summary.Reports.Any(report => !report.Success)
        )
            ? 1
            : 0;
    }
}
