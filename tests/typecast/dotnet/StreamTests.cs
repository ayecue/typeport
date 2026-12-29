using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Json.Envelope;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;
using Typeport.Typecast.Stream.Read;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;
using BinDecl = Typeport.Typecast.TestSupport.Binary.Declarations;
using JsonDecl = Typeport.Typecast.TestSupport.Json.Declarations;

namespace Typeport.Tests.Typecast;

public class StreamTests
{
    private static byte[] EncloseAll(IEnvelope envelope, IEnumerable<byte[]> payloads)
    {
        using var ms = new MemoryStream();
        foreach (var payload in payloads)
        {
            var header = envelope.CreateHeader(payload.Length);
            ms.Write(header);
            ms.Write(payload);
            ms.Write(envelope.Footer);
        }
        return ms.ToArray();
    }

    private static List<byte[]> SplitStream(IEnvelope envelope, byte[] bytes, int chunkSize)
    {
        var stream = new RecordStream(envelope);
        var records = new List<byte[]>();
        for (var offset = 0; offset < bytes.Length; offset += chunkSize)
        {
            var count = Math.Min(chunkSize, bytes.Length - offset);
            var chunk = new byte[count];
            Buffer.BlockCopy(bytes, offset, chunk, 0, count);
            stream.Process(chunk, count, record => records.Add(record));
        }
        Assert.Equal(0, stream.UnreadBytes);
        return records;
    }

    private static BinDecl.Tool BuildBinaryTool(ComplexVector v) =>
        new(
            schema: v.Schema,
            settings: new BinDecl.Settings(
                name: v.Name,
                maxChars: v.MaxChars,
                greeting: v.Greeting,
                level: BinDecl.Level.Warning,
                signal: BinDecl.Signal.Hang,
                extensions: v.Extensions,
                levels: new Dictionary<BinDecl.Level, BinDecl.Signal>
                {
                    [BinDecl.Level.Error] = BinDecl.Signal.Kill,
                    [BinDecl.Level.Warning] = BinDecl.Signal.Hang,
                },
                features: new Dictionary<BinDecl.Feature, bool>
                {
                    [BinDecl.Feature.NumberLiterals] = true,
                    [BinDecl.Feature.StrictMode] = false,
                },
                variables: new Dictionary<string, string> { [v.VariableKey] = v.VariableValue },
                aliases: new Dictionary<string, IReadOnlyList<string>>
                {
                    [v.AliasKey] = v.AliasValues,
                },
                lineLimits: new BinDecl.LineLimits(v.TextPerLine, v.TagsPerLine),
                ratio: v.Ratio
            ),
            dialect: BinDecl.Dialect.MiniScript
        );

    private static JsonDecl.Tool BuildJsonTool(ComplexVector v) =>
        new(
            schema: v.Schema,
            settings: new JsonDecl.Settings(
                name: v.Name,
                maxChars: v.MaxChars,
                greeting: v.Greeting,
                level: JsonDecl.Level.Warning,
                signal: JsonDecl.Signal.Hang,
                extensions: v.Extensions,
                levels: new Dictionary<JsonDecl.Level, JsonDecl.Signal>
                {
                    [JsonDecl.Level.Error] = JsonDecl.Signal.Kill,
                    [JsonDecl.Level.Warning] = JsonDecl.Signal.Hang,
                },
                features: new Dictionary<JsonDecl.Feature, bool>
                {
                    [JsonDecl.Feature.NumberLiterals] = true,
                    [JsonDecl.Feature.StrictMode] = false,
                },
                variables: new Dictionary<string, string> { [v.VariableKey] = v.VariableValue },
                aliases: new Dictionary<string, IReadOnlyList<string>>
                {
                    [v.AliasKey] = v.AliasValues,
                },
                lineLimits: new JsonDecl.LineLimits(v.TextPerLine, v.TagsPerLine),
                ratio: v.Ratio
            ),
            dialect: JsonDecl.Dialect.MiniScript
        );

    private static void AssertBinaryTool(BinDecl.Tool tool, ComplexVector v)
    {
        Assert.Equal(v.Schema, tool.Schema);
        Assert.Equal(BinDecl.Dialect.MiniScript, tool.Dialect);
        Assert.Equal(v.Name, tool.Settings.Name);
        Assert.Equal(v.MaxChars, tool.Settings.MaxChars);
        Assert.Equal(v.Greeting, tool.Settings.Greeting);
        Assert.Equal(BinDecl.Level.Warning, tool.Settings.Level);
        Assert.Equal(BinDecl.Signal.Hang, tool.Settings.Signal);
        Assert.Equal(v.Extensions, tool.Settings.Extensions);
        Assert.Equal(BinDecl.Signal.Kill, tool.Settings.Levels[BinDecl.Level.Error]);
        Assert.Equal(BinDecl.Signal.Hang, tool.Settings.Levels[BinDecl.Level.Warning]);
        Assert.True(tool.Settings.Features[BinDecl.Feature.NumberLiterals]);
        Assert.False(tool.Settings.Features[BinDecl.Feature.StrictMode]);
        Assert.Equal(v.VariableValue, tool.Settings.Variables[v.VariableKey]);
        Assert.Equal(v.AliasValues, tool.Settings.Aliases![v.AliasKey]);
        Assert.Equal(v.TextPerLine, tool.Settings.LineLimits!.TextPerLine);
        Assert.Equal(v.TagsPerLine, tool.Settings.LineLimits!.TagsPerLine);
        Assert.Equal(v.Ratio, tool.Settings.Ratio);
    }

    private static void AssertJsonTool(JsonDecl.Tool tool, ComplexVector v)
    {
        Assert.Equal(v.Schema, tool.Schema);
        Assert.Equal(JsonDecl.Dialect.MiniScript, tool.Dialect);
        Assert.Equal(v.Name, tool.Settings.Name);
        Assert.Equal(v.MaxChars, tool.Settings.MaxChars);
        Assert.Equal(v.Greeting, tool.Settings.Greeting);
        Assert.Equal(JsonDecl.Level.Warning, tool.Settings.Level);
        Assert.Equal(JsonDecl.Signal.Hang, tool.Settings.Signal);
        Assert.Equal(v.Extensions, tool.Settings.Extensions);
        Assert.Equal(JsonDecl.Signal.Kill, tool.Settings.Levels[JsonDecl.Level.Error]);
        Assert.Equal(JsonDecl.Signal.Hang, tool.Settings.Levels[JsonDecl.Level.Warning]);
        Assert.True(tool.Settings.Features[JsonDecl.Feature.NumberLiterals]);
        Assert.False(tool.Settings.Features[JsonDecl.Feature.StrictMode]);
        Assert.Equal(v.VariableValue, tool.Settings.Variables[v.VariableKey]);
        Assert.Equal(v.AliasValues, tool.Settings.Aliases![v.AliasKey]);
        Assert.Equal(v.TextPerLine, tool.Settings.LineLimits!.TextPerLine);
        Assert.Equal(v.TagsPerLine, tool.Settings.LineLimits!.TagsPerLine);
        Assert.Equal(v.Ratio, tool.Settings.Ratio);
    }

    private static void AssertBinaryOutputs(List<BinDecl.Output> outputs, StreamVector v)
    {
        Assert.Equal(3, outputs.Count);
        Assert.Equal(v.Text, Assert.IsType<BinDecl.Output.Text>(outputs[0]).Value);
        var file = Assert.IsType<BinDecl.Output.File>(outputs[1]);
        Assert.Equal(v.FilePath, file.Path);
        Assert.Equal(v.FileAppend, file.Append);
        Assert.IsType<BinDecl.Output.Nothing>(outputs[2]);
    }

    private static void AssertJsonOutputs(List<JsonDecl.Output> outputs, StreamVector v)
    {
        Assert.Equal(3, outputs.Count);
        Assert.Equal(v.Text, Assert.IsType<JsonDecl.Output.Text>(outputs[0]).Value);
        var file = Assert.IsType<JsonDecl.Output.File>(outputs[1]);
        Assert.Equal(v.FilePath, file.Path);
        Assert.Equal(v.FileAppend, file.Append);
        Assert.IsType<JsonDecl.Output.Nothing>(outputs[2]);
    }

    [Fact]
    public void should_preserve_complex_struct_and_union_streams_across_binary_and_json()
    {
        var vector = TypecastVectorLoader.Load();
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        var isTsPhase =
            folder != null
            && string.Equals(
                Path.GetFileName(folder.TrimEnd(Path.DirectorySeparatorChar)),
                "typescript",
                StringComparison.Ordinal
            );

        byte[] EncodeBinTool()
        {
            var writer = new BinaryWriter();
            BinDecl.ToolCodec.Write(writer, BuildBinaryTool(vector.Complex));
            return writer.ToArray();
        }

        byte[] EncodeJsonTool()
        {
            var writer = new JsonWriter();
            JsonDecl.ToolCodec.Write(writer, BuildJsonTool(vector.Complex));
            return writer.ToBytes();
        }

        byte[] EncodeBinStream()
        {
            BinDecl.Output[] items =
            [
                new BinDecl.Output.Text(vector.Streams.Text),
                new BinDecl.Output.File(vector.Streams.FilePath, vector.Streams.FileAppend),
                new BinDecl.Output.Nothing(),
            ];
            return EncloseAll(
                LengthEnvelope.Instance,
                items.Select(item =>
                {
                    var w = new BinaryWriter();
                    BinDecl.OutputCodec.Write(w, item);
                    return w.ToArray();
                })
            );
        }

        byte[] EncodeNdjsonStream()
        {
            JsonDecl.Output[] items =
            [
                new JsonDecl.Output.Text(vector.Streams.Text),
                new JsonDecl.Output.File(vector.Streams.FilePath, vector.Streams.FileAppend),
                new JsonDecl.Output.Nothing(),
            ];
            return EncloseAll(
                NewlineEnvelope.Instance,
                items.Select(item =>
                {
                    var w = new JsonWriter();
                    JsonDecl.OutputCodec.Write(w, item);
                    return w.ToBytes();
                })
            );
        }

        byte[] toolBinBytes;
        byte[] toolJsonBytes;
        byte[] binStreamBytes;
        byte[] ndjsonStreamBytes;

        if (folder == null)
        {
            toolBinBytes = EncodeBinTool();
            toolJsonBytes = EncodeJsonTool();
            binStreamBytes = EncodeBinStream();
            ndjsonStreamBytes = EncodeNdjsonStream();
        }
        else if (isTsPhase)
        {
            var parent = Directory.GetParent(folder)!.FullName;
            toolBinBytes = File.ReadAllBytes(Path.Combine(parent, "typescript-tool.bin"));
            toolJsonBytes = File.ReadAllBytes(Path.Combine(parent, "typescript-tool.json"));
            binStreamBytes = File.ReadAllBytes(
                Path.Combine(parent, "typescript-outputs.bin.stream")
            );
            ndjsonStreamBytes = File.ReadAllBytes(
                Path.Combine(parent, "typescript-outputs.ndjson")
            );
        }
        else
        {
            toolBinBytes = File.ReadAllBytes(Path.Combine(folder, "tool.bin"));
            toolJsonBytes = File.ReadAllBytes(Path.Combine(folder, "tool.json"));
            binStreamBytes = File.ReadAllBytes(Path.Combine(folder, "outputs.bin.stream"));
            ndjsonStreamBytes = File.ReadAllBytes(Path.Combine(folder, "outputs.ndjson"));
        }

        var binReader = new BinaryReader(toolBinBytes);
        AssertBinaryTool(BinDecl.ToolCodec.Read(binReader), vector.Complex);
        binReader.VerifyEnd();

        AssertJsonTool(JsonDecl.ToolCodec.Read(JsonReader.Parse(toolJsonBytes)), vector.Complex);

        var binOutputs = SplitStream(
                LengthEnvelope.Instance,
                binStreamBytes,
                vector.Streams.ChunkSize
            )
            .Select(r =>
            {
                var reader = new BinaryReader(r);
                var value = BinDecl.OutputCodec.Read(reader);
                reader.VerifyEnd();
                return value;
            })
            .ToList();
        AssertBinaryOutputs(binOutputs, vector.Streams);

        var jsonOutputs = SplitStream(
                NewlineEnvelope.Instance,
                ndjsonStreamBytes,
                vector.Streams.ChunkSize
            )
            .Select(r => JsonDecl.OutputCodec.Read(JsonReader.Parse(r)))
            .ToList();
        AssertJsonOutputs(jsonOutputs, vector.Streams);

        if (folder != null && !isTsPhase)
        {
            File.WriteAllBytes(Path.Combine(folder, "dotnet-tool.bin"), EncodeBinTool());
            File.WriteAllBytes(Path.Combine(folder, "dotnet-tool.json"), EncodeJsonTool());
            File.WriteAllBytes(
                Path.Combine(folder, "dotnet-outputs.bin.stream"),
                EncodeBinStream()
            );
            File.WriteAllBytes(Path.Combine(folder, "dotnet-outputs.ndjson"), EncodeNdjsonStream());
        }
    }
}
