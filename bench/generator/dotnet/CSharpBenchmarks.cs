using System.Diagnostics;
using System.Reflection;
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;

namespace Typeport.Generator.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class CSharpBenchmarks
{
    private static readonly string Root = typeof(CSharpBenchmarks)
        .Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
        .Single(attribute => attribute.Key == "Typeport")
        .Value!;
    private static readonly string Cli = Path.Combine(
        Root,
        "target",
        "release",
        OperatingSystem.IsWindows() ? "typeport.exe" : "typeport"
    );
    private DirectoryInfo output = null!;

    [GlobalSetup]
    public void SetUp()
    {
        if (!File.Exists(Cli))
            throw new FileNotFoundException(
                "Run `cargo build --release -p typeport-cli` first.",
                Cli
            );
        output = Directory.CreateTempSubdirectory("typeport-cs-");
    }

    [Benchmark]
    public void GenerateSchema() => Generate("tests/typedef/fixtures/catalog", "--codec", "json");

    [Benchmark]
    public void GenerateProtocol() =>
        Generate("tests/duplex/fixtures/calculator", "--role", "provider");

    private void Generate(string fixture, string option, string value)
    {
        using var process = Process.Start(
            new ProcessStartInfo(Cli)
            {
                WorkingDirectory = Root,
                ArgumentList =
                {
                    "generate",
                    "cs",
                    fixture,
                    option,
                    value,
                    "--out",
                    output.FullName,
                },
                RedirectStandardOutput = true,
            }
        )!;
        process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        if (process.ExitCode != 0)
            throw new InvalidOperationException(
                $"typeport generate cs exited with {process.ExitCode}"
            );
    }

    // The generator skips writes when the file is current.
    [IterationCleanup]
    public void RemoveOutput() => output.EnumerateFiles("*.cs").Single().Delete();

    [GlobalCleanup]
    public void CleanUp() => output.Delete(true);
}
