using Typeport.Typedef.Core.Validation;

namespace Typeport.Typedef.Core.Tests.Validation;

public sealed class RequirementTests
{
    [Fact]
    public void should_assign_fixed_numeric_requirement_values()
    {
        Assert.Equal(typeof(uint), Enum.GetUnderlyingType(typeof(Requirement)));
        Assert.Equal(1u, (uint)Requirement.MinLength);
        Assert.Equal(2u, (uint)Requirement.MaxLength);
        Assert.Equal(3u, (uint)Requirement.Minimum);
        Assert.Equal(4u, (uint)Requirement.Maximum);
        Assert.Equal(5u, (uint)Requirement.Pattern);
        Assert.Equal(5, Enum.GetValues<Requirement>().Length);
        Assert.False(Enum.IsDefined(typeof(Requirement), 0u));
    }

    [Theory]
    [InlineData(Requirement.MinLength, "fewer bytes, items or entries than required")]
    [InlineData(Requirement.MaxLength, "more bytes, items or entries than allowed")]
    [InlineData(Requirement.Minimum, "below the minimum")]
    [InlineData(Requirement.Maximum, "above the maximum")]
    [InlineData(Requirement.Pattern, "doesn't match the pattern")]
    [InlineData((Requirement)0u, "doesn't match the pattern")]
    [InlineData((Requirement)6u, "doesn't match the pattern")]
    [InlineData((Requirement)uint.MaxValue, "doesn't match the pattern")]
    public void should_describe_each_requirement(Requirement requirement, string text)
    {
        Assert.Equal(text, ValidationException.DescribeRequirement(requirement));
    }

    [Theory]
    [InlineData(Requirement.MinLength, 4, "fewer bytes, items or entries than the 4 required")]
    [InlineData(Requirement.MaxLength, 10, "more bytes, items or entries than the 10 allowed")]
    [InlineData(Requirement.Minimum, -3, "below the minimum of -3")]
    [InlineData(Requirement.Maximum, 0, "above the maximum of 0")]
    public void should_describe_requirement_with_its_bound(
        Requirement requirement,
        int bound,
        string text
    )
    {
        Assert.Equal(text, ValidationException.DescribeBound(requirement, bound));
    }

    [Fact]
    public void should_format_string_bound_without_quoting()
    {
        Assert.Equal(
            "below the minimum of three",
            ValidationException.DescribeBound(Requirement.Minimum, "three")
        );
    }

    [Theory]
    [InlineData(Requirement.Pattern)]
    [InlineData((Requirement)0u)]
    [InlineData((Requirement)99u)]
    public void should_ignore_bound_for_pattern_and_unknown_requirements(Requirement requirement)
    {
        Assert.Equal(
            "doesn't match the pattern",
            ValidationException.DescribeBound(requirement, "unused-bound")
        );
    }
}
