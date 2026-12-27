using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests;

public sealed class HttpOptionsTests
{
    [Fact]
    public void should_reject_null_address_with_argument_exception_not_null_subtype()
    {
        var error = Assert.Throws<ArgumentException>(() =>
            new ClientHttpOptions(null!, HttpMode.LongPoll)
        );

        Assert.Equal("address", error.ParamName);
    }

    [Theory]
    [InlineData("api/path")]
    [InlineData("ws://localhost/api")]
    [InlineData("wss://localhost/api")]
    [InlineData("ftp://localhost/")]
    [InlineData("https://user:secret@localhost/")]
    [InlineData("http://localhost/api#frag")]
    public void should_reject_relative_non_http_or_credentialed_urls(string url)
    {
        var address = url.Contains("://") ? new Uri(url) : new Uri(url, UriKind.Relative);

        var error = Assert.Throws<ArgumentException>(() =>
            new ClientHttpOptions(address, HttpMode.LongPoll)
        );

        Assert.Equal("address", error.ParamName);
    }

    [Fact]
    public void should_accept_uppercase_scheme_and_preserve_original_uri_reference()
    {
        var address = new Uri("HTTPS://localhost/api");

        var options = new ClientHttpOptions(address, HttpMode.LongPoll);

        Assert.Same(address, options.Address);
        Assert.Same(HttpMode.LongPoll, options.Mode);
        Assert.Equal("https", options.Address.Scheme);
    }

    [Theory]
    [InlineData(0, 1, 1, "maxPostBytes")]
    [InlineData(-1, 1, 1, "maxPostBytes")]
    [InlineData(1, 0, 1, "maxRecordBytes")]
    [InlineData(1, -5, 1, "maxRecordBytes")]
    [InlineData(1, Records.MaxLength + 1, 1, "maxRecordBytes")]
    [InlineData(1, 1, 0, "maxQueuedBytes")]
    [InlineData(1, 1, -1, "maxQueuedBytes")]
    public void should_reject_invalid_size_limits_with_parameter_name(
        int maxPost,
        int maxRecord,
        int maxQueueBytes,
        string paramName
    )
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new ClientHttpOptions(
                new Uri("http://localhost/"),
                HttpMode.Stream,
                maxPost,
                maxRecord,
                maxQueueBytes
            )
        );

        Assert.Equal(paramName, error.ParamName);
    }

    [Fact]
    public void should_accept_int_max_limits_where_upper_bound_is_not_capped()
    {
        var options = new ClientHttpOptions(
            new Uri("http://localhost/"),
            HttpMode.Stream,
            maxPostBytes: int.MaxValue,
            maxRecordBytes: Records.MaxLength,
            maxQueuedBytes: int.MaxValue
        );

        Assert.Equal(int.MaxValue, options.MaxPostBytes);
        Assert.Equal(Records.MaxLength, options.MaxRecordBytes);
        Assert.Equal(int.MaxValue, options.MaxQueuedBytes);
        Assert.Equal(
            Records.DefaultLimit,
            new ClientHttpOptions(new Uri("http://localhost/"), HttpMode.Events).MaxPostBytes
        );
    }

    [Fact]
    public void should_throw_argument_null_exception_for_null_mode()
    {
        var error = Assert.Throws<ArgumentNullException>(() =>
            new ClientHttpOptions(new Uri("http://localhost/"), null!)
        );

        Assert.Equal("mode", error.ParamName);
    }

    [Fact]
    public void should_build_downstream_uri_preserving_port_query_and_https_scheme()
    {
        var address = new Uri("https://example.test:8443/api/duplex?key=1");

        var longPoll = new ClientHttpOptions(address, HttpMode.LongPoll);
        var events = new ClientHttpOptions(address, HttpMode.Events);
        var stream = new ClientHttpOptions(address, HttpMode.Stream);

        Assert.Equal("/api/duplex?key=1", longPoll.Downstream.PathAndQuery);
        Assert.Equal("/api/duplex/events?key=1", events.Downstream.PathAndQuery);
        Assert.Equal("/api/duplex/stream?key=1", stream.Downstream.PathAndQuery);
        Assert.Equal(8443, stream.Downstream.Port);
        Assert.Equal("https", stream.Downstream.Scheme);
        Assert.Equal("https://example.test:8443/api/duplex?key=1", longPoll.Address.AbsoluteUri);
    }

    [Fact]
    public void should_resolve_root_downstream_paths_without_double_slashes()
    {
        Assert.Equal(
            "/",
            new ClientHttpOptions(new Uri("http://localhost/"), HttpMode.LongPoll)
                .Downstream
                .AbsolutePath
        );
        Assert.Equal(
            "/events",
            new ClientHttpOptions(new Uri("http://localhost"), HttpMode.Events)
                .Downstream
                .AbsolutePath
        );
        Assert.Equal(
            "/events",
            new ClientHttpOptions(new Uri("http://localhost/"), HttpMode.Events)
                .Downstream
                .AbsolutePath
        );
        Assert.Equal(
            "/stream",
            new ClientHttpOptions(new Uri("http://localhost///"), HttpMode.Stream)
                .Downstream
                .AbsolutePath
        );
    }
}
