using Typeport.Typedef.Core.Values;

namespace Typeport.Typedef.Core.Tests.Values;

public class OptionalTests
{
    [Fact]
    public void ShouldContainAValueOnlyWhenGivenOne()
    {
        Optional<int> absent = default;
        Optional<int> present = 3;

        Assert.False(absent.HasValue);
        Assert.Equal(3, present.Value);
        Assert.Throws<InvalidOperationException>(() => absent.Value);
        Assert.Equal(["absent", "3"], new[] { absent.ToString(), present.ToString() });
    }
}
