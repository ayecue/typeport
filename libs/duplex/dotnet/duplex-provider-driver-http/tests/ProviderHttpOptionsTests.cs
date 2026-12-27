using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Provider.Driver.Http;

namespace Typeport.Duplex.Provider.Driver.Http.Tests;

public class ProviderHttpOptionsTests
{
    [Fact]
    public void should_compute_downstream_paths_for_valid_options()
    {
        var longPoll = new ProviderHttpOptions(HttpMode.LongPoll, 4, 8, "/rpc", allowOrigin: "*");
        Assert.Equal("/rpc", longPoll.Path);
        Assert.Equal("/rpc", longPoll.DownstreamPath);
        Assert.Equal("*", longPoll.AllowOrigin);

        var events = new ProviderHttpOptions(
            HttpMode.Events,
            4,
            8,
            allowOrigin: "https://example.com:8443",
            preflightSeconds: 0
        );
        Assert.Equal("/duplex/events", events.DownstreamPath);
        Assert.Equal(0, events.PreflightSeconds);

        var stream = new ProviderHttpOptions(
            HttpMode.Stream,
            4,
            8,
            allowOrigin: "http://localhost:3000",
            preflightSeconds: null
        );
        Assert.Equal("/duplex/stream", stream.DownstreamPath);
        Assert.Null(stream.PreflightSeconds);
    }

    [Fact]
    public void should_reject_invalid_constructor_arguments()
    {
        Assert.Throws<ArgumentNullException>(() => new ProviderHttpOptions(null!, 1, 1));
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 0, 1)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 0)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, maxBodyBytes: 0)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, maxBodyBytes: int.MaxValue)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, maxBacklogBytes: 0)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, pollMilliseconds: 0)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, idleMilliseconds: 0)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, heartbeatMilliseconds: 0)
        );
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, preflightSeconds: -1)
        );
    }

    [Theory]
    [InlineData("")]
    [InlineData("duplex")]
    [InlineData("/duplex?x=1")]
    [InlineData("/duplex#frag")]
    [InlineData("/duplex\\bad")]
    [InlineData("/duplex bad")]
    [InlineData("/duplex\r\n")]
    public void should_reject_invalid_request_paths(string path)
    {
        Assert.Throws<ArgumentException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, path: path)
        );
    }

    [Theory]
    [InlineData("")]
    [InlineData("not-a-uri")]
    [InlineData("ftp://example.com")]
    [InlineData("https://user:pass@example.com")]
    [InlineData("https://example.com/path")]
    [InlineData("https://example.com/?q=1")]
    public void should_reject_invalid_allow_origins(string origin)
    {
        Assert.Throws<ArgumentException>(() =>
            new ProviderHttpOptions(HttpMode.LongPoll, 1, 1, allowOrigin: origin)
        );
    }
}
