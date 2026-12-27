using Typeport.Typedef.Core.Tags;

namespace Typeport.Typedef.Core.Tests.Tags;

public sealed class TagBoundaryTests
{
    [Fact]
    public void should_distinguish_null_tag_value_from_empty_string_value_in_to_string()
    {
        Assert.Equal("@flag", new Tag("flag").ToString());
        Assert.Equal("@flag", new Tag("flag", null).ToString());
        Assert.Equal("@flag()", new Tag("flag", "").ToString());
        Assert.Equal("@flag(0)", new Tag("flag", 0).ToString());
        Assert.Equal("@flag(False)", new Tag("flag", false).ToString());
        Assert.Equal("@note(x(y))", new Tag("note", "x(y)").ToString());
    }

    [Fact]
    public void should_find_tag_even_when_its_value_is_null()
    {
        var target = new Tag("hidden");
        IReadOnlyList<Tag> tags = [new Tag("other", 1), target];

        var match = Tag.Find(tags, "hidden");

        Assert.NotNull(match);
        Assert.Same(target, match);
        Assert.Null(match.Value);
    }

    [Fact]
    public void should_match_tag_names_with_case_sensitivity()
    {
        IReadOnlyList<Tag> tags = [new Tag("alias", "lower"), new Tag("Alias", "upper")];

        Assert.Equal("lower", Tag.Find(tags, "alias")?.Value);
        Assert.Equal("upper", Tag.Find(tags, "Alias")?.Value);
        Assert.Null(Tag.Find(tags, "ALIAS"));
        Assert.Null(Tag.Find(Array.Empty<Tag>(), "alias"));
    }

    [Fact]
    public void should_return_all_matching_tags_in_order_or_empty_sequence()
    {
        IReadOnlyList<Tag> tags =
        [
            new Tag("k", 1),
            new Tag("other", 9),
            new Tag("k", 2),
            new Tag("k", 3),
        ];

        Assert.Equal(
            new object?[] { 1, 2, 3 },
            Tag.FindAll(tags, "k").Select(tag => tag.Value).ToArray()
        );
        Assert.Empty(Tag.FindAll(tags, "missing"));
    }
}
