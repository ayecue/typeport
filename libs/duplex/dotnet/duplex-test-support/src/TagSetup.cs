using Typeport.Duplex.TestSupport.Sensor.Provider;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex.TestSupport;

internal static class TagSetup
{
    internal static IEnumerable<(string Name, object? Value)> ToPairs(IReadOnlyList<Tag> tags) =>
        tags.Select(tag => (tag.Name, tag.Value));
}
