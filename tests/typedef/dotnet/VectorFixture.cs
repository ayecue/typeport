using System.Text.Json;

namespace Typeport.Tests.Typedef;

internal static class TypedefVectorLoader
{
    public static TypedefVector Load()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (
            dir != null
            && !File.Exists(Path.Combine(dir.FullName, "tests/typedef/vectors/compatibility.json"))
        )
            dir = dir.Parent;
        var path = Path.Combine(
            (dir ?? throw new FileNotFoundException("typedef compatibility.json")).FullName,
            "tests/typedef/vectors/compatibility.json"
        );
        var raw = JsonSerializer.Deserialize<RawTypedefVector>(
            File.ReadAllText(path),
            new JsonSerializerOptions { PropertyNameCaseInsensitive = true }
        )!;
        return new TypedefVector(
            raw.Metadata,
            raw.Overlay,
            new VersionsVector(
                raw.Versions.Length,
                raw.Versions.Marks,
                raw.Versions.Minor0Bytes.Select(b => (byte)b).ToArray(),
                raw.Versions.Minor0RestoredMarks,
                raw.Versions.Minor1Bytes.Select(b => (byte)b).ToArray(),
                raw.Versions.Minor1Marks
            )
        );
    }

    private sealed record RawTypedefVector(
        MetadataVector Metadata,
        OverlayVector Overlay,
        RawVersionsVector Versions
    );

    private sealed record RawVersionsVector(
        uint Length,
        uint Marks,
        int[] Minor0Bytes,
        uint Minor0RestoredMarks,
        int[] Minor1Bytes,
        uint Minor1Marks
    );
}

internal sealed record TypedefVector(
    MetadataVector Metadata,
    OverlayVector Overlay,
    VersionsVector Versions
);

internal sealed record MetadataVector(
    string Tag,
    string WrongCaseTag,
    string ExpectedField,
    string ExpectedValue,
    string ExpectedDefault
);

internal sealed record OverlayVector(
    uint InitialTextPerLine,
    uint InitialTagsPerLine,
    uint?[] ExpectedTagsPerLine
);

internal sealed record VersionsVector(
    uint Length,
    uint Marks,
    byte[] Minor0Bytes,
    uint Minor0RestoredMarks,
    byte[] Minor1Bytes,
    uint Minor1Marks
);
