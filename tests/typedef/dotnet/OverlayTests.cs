using System.Text.Json;
using Typeport.Typedef.Core.Values;
using Typeport.Typedef.TestSupport.Declarations;
using Xunit;

namespace Typeport.Tests.Typedef;

public class OverlayTests
{
    [Fact]
    public void should_distinguish_omitted_null_and_numeric_overlay_values()
    {
        var vector = TypedefVectorLoader.Load().Overlay;
        var original = new LineLimits(vector.InitialTextPerLine, vector.InitialTagsPerLine);
        Optional<uint?>[] changes = [default, new(null), new(0), new(uint.MaxValue)];
        var values = changes
            .Select(change => new LineLimitsOverlay(tagsPerLine: change).Apply(original))
            .ToArray();
        Assert.All(values, limits => Assert.Equal(vector.InitialTextPerLine, limits.TextPerLine));
        var tags = values.Select(limits => limits.TagsPerLine).ToArray();
        Assert.Equal(vector.ExpectedTagsPerLine, tags);
        Assert.Equal(vector.InitialTagsPerLine, original.TagsPerLine);

        if (Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE") is string folder)
        {
            var input = File.ReadAllText(Path.Combine(folder, "overlay.json"));
            Assert.Equal(tags, JsonSerializer.Deserialize<uint?[]>(input));
            File.WriteAllText(Path.Combine(folder, "tags.json"), JsonSerializer.Serialize(tags));
        }
    }
}
