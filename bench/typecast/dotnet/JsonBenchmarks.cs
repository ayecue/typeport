using System.Text;
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Values;
using Typeport.Typecast.Json.Write;
using Typeport.Typecast.TestSupport.Json.Declarations;
using Typeport.Typecast.TestSupport.Support;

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

    [Benchmark]
    public IReadOnlyList<Settings> ReadValidated() =>
        JsonReader.Parse(bytes, validates: true).ReadDocument(Codec.Read);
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

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class JsonNumberBenchmarks
{
    private const int Count = 4096;
    private static readonly IJsonCodec<IReadOnlyList<uint>> U32List = JsonValue.CreateList(
        JsonValue.U32
    );
    private static readonly IJsonCodec<IReadOnlyList<float>> F32List = JsonValue.CreateList(
        JsonValue.F32
    );
    private static readonly IJsonCodec<IReadOnlyList<double>> F64List = JsonValue.CreateList(
        JsonValue.F64
    );
    private static readonly IJsonCodec<IReadOnlyList<ulong>> U64List = JsonValue.CreateList(
        JsonValue.U64
    );

    private uint[] u32Values = [];
    private float[] f32Values = [];
    private double[] f64Values = [];
    private ulong[] u64Values = [];
    private byte[] u32Bytes = [];
    private byte[] f32Bytes = [];
    private byte[] f64Bytes = [];
    private byte[] u64Bytes = [];

    [GlobalSetup]
    public void SetUp()
    {
        u32Values = Enumerable.Range(0, Count).Select(index => (uint)index * 7919u).ToArray();
        f32Values = Enumerable.Range(0, Count).Select(index => index + 1f / 3f).ToArray();
        f64Values = Enumerable.Range(0, Count).Select(index => index * 1.1).ToArray();
        u64Values = Enumerable
            .Range(0, Count)
            .Select(index => (ulong)index * 1_000_000_007ul)
            .ToArray();
        u32Bytes = WriteU32();
        f32Bytes = WriteF32();
        f64Bytes = WriteF64();
        u64Bytes = WriteU64();
    }

    [Benchmark]
    public byte[] WriteU32()
    {
        var writer = new JsonWriter();
        U32List.Write(writer, u32Values);
        return writer.ToBytes();
    }

    [Benchmark]
    public IReadOnlyList<uint> ReadU32() => JsonReader.Parse(u32Bytes).ReadDocument(U32List.Read);

    [Benchmark]
    public byte[] WriteF32()
    {
        var writer = new JsonWriter();
        F32List.Write(writer, f32Values);
        return writer.ToBytes();
    }

    [Benchmark]
    public IReadOnlyList<float> ReadF32() => JsonReader.Parse(f32Bytes).ReadDocument(F32List.Read);

    [Benchmark]
    public byte[] WriteF64()
    {
        var writer = new JsonWriter();
        F64List.Write(writer, f64Values);
        return writer.ToBytes();
    }

    [Benchmark]
    public IReadOnlyList<double> ReadF64() => JsonReader.Parse(f64Bytes).ReadDocument(F64List.Read);

    [Benchmark]
    public byte[] WriteU64()
    {
        var writer = new JsonWriter();
        U64List.Write(writer, u64Values);
        return writer.ToBytes();
    }

    [Benchmark]
    public IReadOnlyList<ulong> ReadU64() => JsonReader.Parse(u64Bytes).ReadDocument(U64List.Read);
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class JsonBytesBenchmarks
{
    private byte[] payload = [];
    private byte[] bytes = [];

    [Params(32, 1 << 10, 1 << 20)]
    public int Length { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        payload = new byte[Length];
        for (var index = 0; index < Length; index++)
        {
            payload[index] = (byte)(index & 0xff);
        }
        bytes = Write();
    }

    [Benchmark]
    public byte[] Write()
    {
        var writer = new JsonWriter();
        JsonValue.Bytes.Write(writer, payload);
        return writer.ToBytes();
    }

    [Benchmark]
    public byte[] Read() => JsonReader.Parse(bytes).ReadDocument(JsonValue.Bytes.Read);
}
