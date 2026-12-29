using System.Text;
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Typecast.Termbase.Read;
using Typeport.Typecast.Termbase.Write;
using Typeport.Typecast.TestSupport.Support;
using Typeport.Typecast.TestSupport.Termbase.SceneSchema;

namespace Typeport.Typecast.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class TermbaseDocumentBenchmarks
{
    private Scene[] scenes = [];
    private string encoded = "";

    [Params(1, 1000)]
    public int Count { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        var sample = new Scene(
            id: ulong.MaxValue,
            small: -128,
            count: 16_384,
            offset: -9_007_199_254_740_993L,
            isVisible: true,
            side: Side.Bottom,
            origin: new Point(-3, 4),
            path: [new Point(0, 0), new Point(10, -20)],
            grid:
            [
                [1, -2],
                [],
            ],
            title: "a;b\u001b\u0007\n\r~t\U0001F600",
            notes: [new Note("root", ["one", ""])],
            shapes:
            [
                new Shape.Empty(),
                new Shape.Dot(new Point(1, 2), 0xff00_00ffu),
                new Shape.Label(new Point(3, 4), "hi"),
                new Shape.Bitmap(2, [0, 16_384]),
            ],
            pixels: [3, 255, 4095, 16_383],
            levels: [0, 255],
            turns: [new Turn(12.5, 90.0, 1.0), new Turn(-0.00390625, 1e-7, 0.1 + 0.2)],
            caption: new Note("~", ["caption"]),
            anchor: null,
            limits: [9, null]
        );
        scenes = Enumerable.Repeat(sample, Count).ToArray();
        encoded = Write();
    }

    [Benchmark]
    public string Write() =>
        TermbaseCodecFixture.Encode(writer =>
        {
            writer.WriteLength(scenes.Length);
            for (var index = 0; index < scenes.Length; index++)
            {
                SceneCodec.Write(writer, scenes[index]);
            }
        });

    [Benchmark]
    public Scene[] Read() =>
        TermbaseCodecFixture.Decode(
            reader =>
            {
                var length = reader.ReadLength();
                var result = new Scene[length];
                for (var index = 0; index < length; index++)
                {
                    result[index] = SceneCodec.Read(reader);
                }
                return result;
            },
            encoded
        );
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class TermbaseStringBenchmarks
{
    private string text = "";
    private string encoded = "";

    [Params("ascii", "multilingual", "escaped")]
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
            _ => "a line\n~tilde\r\u0007\u001b",
        };
        text = new StringBuilder()
            .Insert(0, pattern, Math.Max(1, Length / pattern.Length))
            .ToString();
        encoded = Write();
    }

    [Benchmark]
    public string Write() => TermbaseCodecFixture.Encode(writer => writer.WriteString(text));

    [Benchmark]
    public string Read() => TermbaseCodecFixture.Decode(reader => reader.ReadString(), encoded);
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class TermbaseNumberBenchmarks
{
    private const int Count = 4096;

    private uint[] u32Values = [];
    private double[] f64Values = [];
    private ulong[] u64Values = [];
    private ushort[] unitValues = [];
    private string u32Encoded = "";
    private string f64Encoded = "";
    private string u64Encoded = "";
    private string unitEncoded = "";

    [GlobalSetup]
    public void SetUp()
    {
        u32Values = Enumerable.Range(0, Count).Select(index => (uint)index * 7919u).ToArray();
        f64Values = Enumerable.Range(0, Count).Select(index => index * 1.1).ToArray();
        u64Values = Enumerable
            .Range(0, Count)
            .Select(index => (ulong)index * 1_000_000_007ul)
            .ToArray();
        unitValues = Enumerable
            .Range(0, Count)
            .Select(index => unchecked((ushort)(index * 17)))
            .ToArray();
        u32Encoded = WriteU32();
        f64Encoded = WriteF64();
        u64Encoded = WriteU64();
        unitEncoded = WriteUnits();
    }

    [Benchmark]
    public string WriteU32() =>
        TermbaseCodecFixture.Encode(writer =>
        {
            writer.WriteLength(u32Values.Length);
            for (var index = 0; index < u32Values.Length; index++)
            {
                writer.WriteU32(u32Values[index]);
            }
        });

    [Benchmark]
    public ulong ReadU32() =>
        TermbaseCodecFixture.Decode(
            reader =>
            {
                var length = reader.ReadLength();
                var sum = 0ul;
                for (var index = 0; index < length; index++)
                {
                    sum += reader.ReadU32();
                }
                return sum;
            },
            u32Encoded
        );

    [Benchmark]
    public string WriteF64() =>
        TermbaseCodecFixture.Encode(writer =>
        {
            writer.WriteLength(f64Values.Length);
            for (var index = 0; index < f64Values.Length; index++)
            {
                writer.WriteF64(f64Values[index]);
            }
        });

    [Benchmark]
    public double ReadF64() =>
        TermbaseCodecFixture.Decode(
            reader =>
            {
                var length = reader.ReadLength();
                var sum = 0.0;
                for (var index = 0; index < length; index++)
                {
                    sum += reader.ReadF64();
                }
                return sum;
            },
            f64Encoded
        );

    [Benchmark]
    public string WriteU64() =>
        TermbaseCodecFixture.Encode(writer =>
        {
            writer.WriteLength(u64Values.Length);
            for (var index = 0; index < u64Values.Length; index++)
            {
                writer.WriteU64(u64Values[index]);
            }
        });

    [Benchmark]
    public ulong ReadU64() =>
        TermbaseCodecFixture.Decode(
            reader =>
            {
                var length = reader.ReadLength();
                var sum = 0ul;
                for (var index = 0; index < length; index++)
                {
                    sum += reader.ReadU64();
                }
                return sum;
            },
            u64Encoded
        );

    [Benchmark]
    public string WriteUnits() =>
        TermbaseCodecFixture.Encode(writer => writer.WriteUnits(unitValues));

    [Benchmark]
    public List<ushort> ReadUnits() =>
        TermbaseCodecFixture.Decode(reader => reader.ReadUnitsU16(), unitEncoded);
}
