using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Typedef.Core.Tags;
using Typeport.Typedef.TestSupport.Declarations;

namespace Typeport.Typedef.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class DeclarationBenchmarks
{
    private readonly Settings settings = new();
    private readonly SettingsOverlay overlay = new(
        greeting: "hi",
        levels: new Dictionary<Level, Signal> { [Level.Warning] = Signal.Hang },
        lineLimits: new LineLimitsOverlay(tagsPerLine: 4u)
    );

    [Benchmark]
    public Settings CreateDefaults() => new();

    [Benchmark]
    public Settings ApplyOverlay() => overlay.Apply(settings);

    [Benchmark]
    public Tag? FindFieldTag() => Tag.Find(LineLimits.StructType.Fields[0].Tags, "scale");
}
