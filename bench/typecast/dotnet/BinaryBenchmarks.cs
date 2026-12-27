using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using BinaryDecls = Typeport.Typecast.TestSupport.Binary.Declarations;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class BinaryDocumentBenchmarks
{
    private readonly BinaryWriter writer = new();
    private BinaryDecls.Settings[] settings = [];
    private byte[] bytes = [];

    [Params(1, 1000)]
    public int Count { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        var sample = new BinaryDecls.Settings(
            level: BinaryDecls.Level.Warning,
            signal: BinaryDecls.Signal.Hang,
            levels: new Dictionary<BinaryDecls.Level, BinaryDecls.Signal>
            {
                [BinaryDecls.Level.Info] = BinaryDecls.Signal.Hang,
                [BinaryDecls.Level.Error] = BinaryDecls.Signal.Kill,
            },
            aliases: new Dictionary<string, IReadOnlyList<string>> { ["ls"] = ["dir"] },
            lineLimits: new BinaryDecls.LineLimits(textPerLine: 80, tagsPerLine: 12),
            ratio: -0.25
        );
        settings = Enumerable.Repeat(sample, Count).ToArray();
        bytes = WriteOwned();
    }

    [Benchmark]
    public int WriteBorrowed()
    {
        writer.Reset();
        if (Count == 1)
        {
            BinaryDecls.SettingsCodec.Write(writer, settings[0]);
        }
        else
        {
            writer.WriteLength(settings.Length);
            for (var index = 0; index < settings.Length; index++)
            {
                BinaryDecls.SettingsCodec.Write(writer, settings[index]);
            }
        }
        return writer.Size;
    }

    [Benchmark]
    public byte[] WriteOwned()
    {
        WriteBorrowed();
        return writer.ToArray();
    }

    [Benchmark]
    public BinaryDecls.Settings[] Read()
    {
        var reader = new BinaryReader(bytes);
        if (Count == 1)
        {
            var single = BinaryDecls.SettingsCodec.Read(reader);
            reader.VerifyEnd();
            return [single];
        }
        var count = reader.ReadLength();
        var items = new BinaryDecls.Settings[count];
        for (var index = 0; index < count; index++)
        {
            items[index] = BinaryDecls.SettingsCodec.Read(reader);
        }
        reader.VerifyEnd();
        return items;
    }
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class BinaryStringBenchmarks
{
    private readonly BinaryWriter writer = new();
    private string text = "";
    private byte[] utf8 = [];
    private byte[] utf16 = [];

    [Params("ascii", "latin", "cjk")]
    public string Script { get; set; } = "";

    [Params(16, 1 << 10, 1 << 20)]
    public int Length { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        var ch = Script switch
        {
            "ascii" => 'a',
            "latin" => 'é',
            _ => '東',
        };
        text = new string(ch, Length);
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
    private byte[] floats = [];
    private byte[] doubles = [];
    private byte[] integers = [];
    private byte[] wideIntegers = [];

    [GlobalSetup]
    public void SetUp()
    {
        WriteF32();
        floats = writer.ToArray();
        WriteF64();
        doubles = writer.ToArray();
        WriteU32();
        integers = writer.ToArray();
        WriteU64();
        wideIntegers = writer.ToArray();
    }

    [Benchmark]
    public void WriteF32()
    {
        writer.Reset();
        for (var index = 0; index < Count; index++)
        {
            writer.WriteF32(index + 1f / 3f);
        }
    }

    [Benchmark]
    public float ReadF32()
    {
        var reader = new BinaryReader(floats);
        var sum = 0f;
        for (var index = 0; index < Count; index++)
        {
            sum += reader.ReadF32();
        }
        return sum;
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

    [Benchmark]
    public void WriteU64()
    {
        writer.Reset();
        for (var index = 0ul; index < Count; index++)
        {
            writer.WriteU64(index * 1_000_000_007ul);
        }
    }

    [Benchmark]
    public ulong ReadU64()
    {
        var reader = new BinaryReader(wideIntegers);
        var sum = 0ul;
        for (var index = 0; index < Count; index++)
        {
            sum += reader.ReadU64();
        }
        return sum;
    }
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class BinaryBytesBenchmarks
{
    private readonly BinaryWriter writer = new();
    private byte[] payload = [];
    private byte[] encoded = [];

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
        Write();
        encoded = writer.ToArray();
    }

    [Benchmark]
    public void Write()
    {
        writer.Reset();
        writer.WriteBytes(payload);
    }

    [Benchmark]
    public byte[] Read() => new BinaryReader(encoded).ReadBytes();
}
