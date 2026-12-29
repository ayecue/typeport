using System.Text.Json;

namespace Typeport.Tests.Typecast;

internal static class TypecastVectorLoader
{
    public static string FindRepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (
            dir != null
            && !File.Exists(Path.Combine(dir.FullName, "tests/typecast/vectors/compatibility.json"))
        )
            dir = dir.Parent;
        return (dir ?? throw new FileNotFoundException("typecast compatibility.json")).FullName;
    }

    public static TypecastVector Load()
    {
        var path = Path.Combine(FindRepoRoot(), "tests/typecast/vectors/compatibility.json");
        var raw = JsonSerializer.Deserialize<RawTypecastVector>(
            File.ReadAllText(path),
            new JsonSerializerOptions { PropertyNameCaseInsensitive = true }
        )!;
        return new TypecastVector(
            new IntegerVector(
                raw.Integers.Value,
                raw.Integers.BinaryBytes.Select(b => (byte)b).ToArray(),
                raw.Integers.TruncatedVarint.Select(b => (byte)b).ToArray(),
                raw.Integers.OverflowJson
            ),
            raw.Strings,
            raw.Complex,
            raw.Streams
        );
    }

    private sealed record RawTypecastVector(
        RawIntegerVector Integers,
        StringCase[] Strings,
        ComplexVector Complex,
        StreamVector Streams
    );

    private sealed record RawIntegerVector(
        string Value,
        int[] BinaryBytes,
        int[] TruncatedVarint,
        string OverflowJson
    );
}

internal sealed record TypecastVector(
    IntegerVector Integers,
    StringCase[] Strings,
    ComplexVector Complex,
    StreamVector Streams
);

internal sealed record IntegerVector(
    string Value,
    byte[] BinaryBytes,
    byte[] TruncatedVarint,
    string OverflowJson
);

internal sealed record StringCase(string Name, string Body, string? Failure);

internal sealed record ComplexVector(
    string Schema,
    string Dialect,
    string Name,
    uint MaxChars,
    string Greeting,
    string Level,
    string Signal,
    string[] Extensions,
    string VariableKey,
    string VariableValue,
    string AliasKey,
    string[] AliasValues,
    uint TextPerLine,
    uint TagsPerLine,
    double Ratio
);

internal sealed record StreamVector(int ChunkSize, string Text, string FilePath, bool FileAppend);
