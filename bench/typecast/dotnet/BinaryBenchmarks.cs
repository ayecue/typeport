using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class BinaryStringBenchmarks
{
    private readonly BinaryWriter writer = new();
    private string text = "";
    private byte[] utf8 = [];
    private byte[] utf16 = [];

    [Params("ascii", "cjk")]
    public string Script { get; set; } = "";

    [Params(16, 1 << 10, 1 << 20)]
    public int Length { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        text = new string(Script == "ascii" ? 'a' : '東', Length);
        WriteUtf8();
        utf8 = writer.ToArray();
        WriteUtf16Le();
        utf16 = writer.ToArray();
    }

    [Benchmark]
    public void WriteUtf8()
    {
        writer.Reset();
        writer.WriteString(text);
    }

    [Benchmark]
    public string ReadUtf8() => new BinaryReader(utf8).ReadString();

    [Benchmark]
    public void WriteUtf16Le()
    {
        writer.Reset();
        writer.WriteUtf16Le(text);
    }

    [Benchmark]
    public string ReadUtf16Le() => new BinaryReader(utf16).ReadUtf16Le();
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class BinaryNumberBenchmarks
{
    private const int Count = 4096;
    private readonly BinaryWriter writer = new();
    private byte[] doubles = [];
    private byte[] integers = [];

    [GlobalSetup]
    public void SetUp()
    {
        WriteF64();
        doubles = writer.ToArray();
        WriteU32();
        integers = writer.ToArray();
    }

    [Benchmark]
    public void WriteF64()
    {
        writer.Reset();
        for (var index = 0; index < Count; index++)
        {
            writer.WriteF64(index * 1.1);
        }
    }

    [Benchmark]
    public double ReadF64()
    {
        var reader = new BinaryReader(doubles);
        var sum = 0.0;
        for (var index = 0; index < Count; index++)
        {
            sum += reader.ReadF64();
        }
        return sum;
    }

    [Benchmark]
    public void WriteU32()
    {
        writer.Reset();
        for (var index = 0u; index < Count; index++)
        {
            writer.WriteU32(index * 7919);
        }
    }

    [Benchmark]
    public ulong ReadU32()
    {
        var reader = new BinaryReader(integers);
        var sum = 0ul;
        for (var index = 0; index < Count; index++)
        {
            sum += reader.ReadU32();
        }
        return sum;
    }
}
