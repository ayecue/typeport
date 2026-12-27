using Typeport.Typedef.Core.Validation;

namespace Typeport.Typedef.Core.Tests.Validation;

public class ValidationTests
{
    [Fact]
    public void should_name_the_requirement_and_the_path()
    {
        var error = new ValidationException(Requirement.MaxLength, [1u, 2u]);

        Assert.Equal("more bytes, items or entries than allowed at [1, 2]", error.Message);
        Assert.Equal([1u, 2u], error.Path);
    }
}
