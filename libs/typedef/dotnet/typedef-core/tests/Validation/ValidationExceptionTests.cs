using Typeport.Typedef.Core.Validation;

namespace Typeport.Typedef.Core.Tests.Validation;

public sealed class ValidationExceptionTests
{
    [Fact]
    public void should_format_empty_path_for_root_value()
    {
        uint[] path = [];
        var error = new ValidationException(Requirement.Minimum, path);

        Assert.Equal("below the minimum at []", error.Message);
        Assert.Equal(Requirement.Minimum, error.Requirement);
        Assert.Same(path, error.Path);
        Assert.Empty(error.Path);
        Assert.Null(error.InnerException);
    }

    [Fact]
    public void should_format_nested_indices_with_comma_separator()
    {
        var error = new ValidationException(Requirement.Pattern, new uint[] { 0, 12, 3 });

        Assert.Equal("doesn't match the pattern at [0, 12, 3]", error.Message);
        Assert.Equal(new uint[] { 0, 12, 3 }, error.Path);
    }

    [Fact]
    public void should_format_max_uint_index_boundary()
    {
        var error = new ValidationException(Requirement.Maximum, new uint[] { uint.MaxValue });

        Assert.Equal("above the maximum at [4294967295]", error.Message);
        Assert.Single(error.Path);
    }
}
