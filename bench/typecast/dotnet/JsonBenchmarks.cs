using System.Text;
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Tests.Declarations;
using Typeport.Typecast.Json.Tests.Support;
using Typeport.Typecast.Json.Values;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class JsonDocumentBenchmarks
{
    private static readonly IJsonCodec<IReadOnlyList<Settings>> Codec = JsonValue.CreateList(
        new JsonCodec<Settings>(SettingsCodec.Write, SettingsCodec.Read)
    );

    private IReadOnlyList<Settings> settings = [];
    private byte[] bytes = [];

    [Params(1, 1000)]
    public int Count { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        settings = Enumerable.Repeat(SettingsFixture.CreateSettings(), Count).ToArray();
        bytes = Write();
    }

    [Benchmark]
    public byte[] Write()
    {
        var writer = new JsonWriter();
        Codec.Write(writer, settings);
        return writer.ToBytes();
    }

    [Benchmark]
    public IReadOnlyList<Settings> Read() => JsonReader.Parse(bytes).ReadDocument(Codec.Read);
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class JsonStringBenchmarks
{
    private string text = "";
    private byte[] bytes = [];

    [Params("ascii", "multilingual", "source", "escaped")]
    public string Content { get; set; } = "";

    [Params(16, 1 << 10, 1 << 20)]
    public int Length { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        var pattern = Content switch
        {
            "ascii" => "abcdefgh",
            "multilingual" => "abé東🙂",
            "source" => "    let value = compute(input, 42);\n",
            _ => "a line\n\"quoted\"\t",
        };
        text = new StringBuilder()
            .Insert(0, pattern, Math.Max(1, Length / pattern.Length))
            .ToString();
        bytes = Write();
    }

    [Benchmark]
    public byte[] Write()
    {
        var writer = new JsonWriter();
        writer.WriteString(text);
        return writer.ToBytes();
    }

    [Benchmark]
    public string Read() => JsonReader.Parse(bytes).ReadString();
}
