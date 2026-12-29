using Typeport.Typedef.Core.Tags;
using static Typeport.Typedef.TestSupport.Support.TagSetup;

namespace Typeport.Typedef.Core.Tests.Tags;

public class TagTests
{
    [Fact]
    public void should_find_the_first_tag_of_a_name()
    {
        Assert.Equal("a", Tag.Find(AliasTags, "alias")?.Value);
        Assert.Null(Tag.Find(AliasTags, "range"));
    }

    [Fact]
    public void should_find_every_tag_of_a_name_in_order()
    {
        Assert.Equal(["a", "b"], Tag.FindAll(AliasTags, "alias").Select(tag => tag.Value));
    }

    [Fact]
    public void should_write_a_tag_as_its_annotation()
    {
        Assert.Equal(["@alias(a)", "@hidden"], AliasTags.Take(2).Select(tag => tag.ToString()));
    }

    [Fact]
    public void should_find_the_first_field_with_a_tag()
    {
        IReadOnlyList<FieldType> fields =
        [
            new FieldType("name", typeof(string), [], instance => instance),
            new FieldType("secret", typeof(string), [new Tag("hidden")], instance => instance),
        ];

        Assert.Equal("secret", FieldType.FindByTag(fields, "hidden")?.Name);
    }

    [Fact]
    public void should_find_the_member_of_a_value()
    {
        var enumeration = new EnumType(
            "Unit",
            [],
            [new MemberType("Celsius", 0, []), new MemberType("Kelvin", 5, [])]
        );

        Assert.Equal("Kelvin", enumeration.GetMember(5)?.Name);
        Assert.Null(enumeration.GetMember(1));
    }
}
