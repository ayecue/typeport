using System.Text.Json;
using Typeport.Typedef.Core.Tests.Declarations;
using Typeport.Typedef.Core.Values;
using Xunit;

namespace Typeport.Tests.Typedef;

public class OverlayTests
{
    [Fact]
    public void should_distinguish_omitted_null_and_numeric_overlay_values()
    {
        var original = new LineLimits(80, 4);
        Optional<uint?>[] changes = [default, new(null), new(0), new(uint.MaxValue)];
        var values = changes
            .Select(change => new LineLimitsOverlay(tagsPerLine: change).Apply(original))
            .ToArray();
        Assert.All(values, limits => Assert.Equal(80u, limits.TextPerLine));
        var tags = values.Select(limits => limits.TagsPerLine).ToArray();
        Assert.Equal<uint?>([4, null, 0, uint.MaxValue], tags);
        Assert.Equal(4u, original.TagsPerLine);

        if (Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE") is string folder)
        {
            var input = File.ReadAllText(Path.Combine(folder, "overlay.json"));
            Assert.Equal(tags, JsonSerializer.Deserialize<uint?[]>(input));
            File.WriteAllText(Path.Combine(folder, "tags.json"), JsonSerializer.Serialize(tags));
        }
    }
}
