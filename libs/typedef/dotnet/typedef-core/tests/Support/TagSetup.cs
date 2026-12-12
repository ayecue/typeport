using Typeport.Typedef.Core.Tags;

namespace Typeport.Typedef.Core.Tests.Support;

public static class TagSetup
{
    public static readonly IReadOnlyList<Tag> AliasTags =
    [
        new Tag("alias", "a"),
        new Tag("hidden"),
        new Tag("alias", "b"),
    ];
}
