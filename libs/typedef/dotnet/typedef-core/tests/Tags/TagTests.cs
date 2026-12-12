using Typeport.Typedef.Core.Tags;
using static Typeport.Typedef.Core.Tests.Support.TagSetup;

namespace Typeport.Typedef.Core.Tests.Tags;

public class TagTests
{
    [Fact]
    public void ShouldFindTheFirstTagOfAName()
    {
        Assert.Equal("a", Tag.Find(AliasTags, "alias")?.Value);
        Assert.Null(Tag.Find(AliasTags, "range"));
    }

    [Fact]
    public void ShouldFindEveryTagOfANameInOrder()
    {
        Assert.Equal(["a", "b"], Tag.FindAll(AliasTags, "alias").Select(tag => tag.Value));
    }

    [Fact]
    public void ShouldWriteATagAsItsAnnotation()
    {
        Assert.Equal(["@alias(a)", "@hidden"], AliasTags.Take(2).Select(tag => tag.ToString()));
    }

    [Fact]
    public void ShouldFindTheFirstFieldWithATag()
    {
        IReadOnlyList<FieldType> fields =
        [
            new FieldType("name", typeof(string), [], instance => instance),
            new FieldType("secret", typeof(string), [new Tag("hidden")], instance => instance),
        ];

        Assert.Equal("secret", FieldType.FindByTag(fields, "hidden")?.Name);
    }

    [Fact]
    public void ShouldFindTheMemberOfAValue()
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
