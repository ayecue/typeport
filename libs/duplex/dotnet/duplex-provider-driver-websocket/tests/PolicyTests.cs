using System.Net;
using static Typeport.Duplex.Provider.Driver.WebSocket.Tests.Support.TestHost;

namespace Typeport.Duplex.Provider.Driver.WebSocket.Tests;

public class PolicyTests
{
    [Theory]
    [InlineData(null, true)]
    [InlineData("https://example.com", true)]
    [InlineData("http://example.com", false)]
    [InlineData("https://example.com:444", false)]
    [InlineData("https://example.com.evil.test", false)]
    [InlineData("https://example.com, https://example.com", false)]
    [InlineData("null", false)]
    public void should_match_an_exact_origin(string? origin, bool isAllowed) =>
        Assert.Equal(
            isAllowed,
            OriginPolicy.CreateExact("https://example.com").Allows(origin, Authority)
        );

    [Theory]
    [InlineData(null, Authority, true)]
    [InlineData("http://example.com:8080", Authority, true)]
    [InlineData("https://EXAMPLE.com:8080", Authority, true)]
    [InlineData("http://example.com", Authority, false)]
    [InlineData("http://evil.test:8080", Authority, false)]
    [InlineData("null", Authority, false)]
    [InlineData("", Authority, false)]
    [InlineData("http://", "", false)]
    [InlineData("http://example.com", null, false)]
    public void should_compare_the_origin_with_the_host(
        string? origin,
        string? host,
        bool isAllowed
    ) => Assert.Equal(isAllowed, OriginPolicy.SameHost.Allows(origin, host));

    [Fact]
    public void should_allow_any_origin_only_on_request() =>
        Assert.True(OriginPolicy.Any.Allows("null", null));

    [Theory]
    [InlineData("example.com")]
    [InlineData("https://example.com/")]
    [InlineData("https://example.com/path")]
    [InlineData("https://user@example.com")]
    [InlineData("ws://example.com")]
    [InlineData("null")]
    public void should_reject_a_value_no_browser_sends(string origin) =>
        Assert.Throws<ArgumentException>(() => OriginPolicy.CreateExact(origin));

    [Fact]
    public void should_check_the_path_before_the_origin()
    {
        var policy = new UpgradePolicy("/duplex", OriginPolicy.CreateExact("https://example.com"));

        Assert.Equal(HttpStatusCode.NotFound, policy.FindRefusal("/other", "null", Authority));
        Assert.Equal(HttpStatusCode.NotFound, policy.FindRefusal("/duplex/", null, Authority));
        Assert.Equal(HttpStatusCode.Forbidden, policy.FindRefusal("/duplex", "null", Authority));
        Assert.Null(policy.FindRefusal("/duplex", null, Authority));
    }

    [Theory]
    [InlineData("duplex")]
    [InlineData("/duplex?a=b")]
    [InlineData("/duplex#a")]
    public void should_reject_a_path_no_request_has(string path) =>
        Assert.Throws<ArgumentException>(() => new UpgradePolicy(path, OriginPolicy.Any));
}
