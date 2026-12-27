using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests;

public sealed class HttpModeTests
{
    [Fact]
    public void should_expose_fixed_mode_metadata_and_stream_window()
    {
        Assert.Equal("http", HttpMode.LongPoll.Name);
        Assert.Equal("", HttpMode.LongPoll.Suffix);
        Assert.Equal(Headers.Binary, HttpMode.LongPoll.ContentType);

        Assert.Equal("sse", HttpMode.Events.Name);
        Assert.Equal("/events", HttpMode.Events.Suffix);
        Assert.Equal("text/event-stream", HttpMode.Events.ContentType);

        Assert.Equal("http_stream", HttpMode.Stream.Name);
        Assert.Equal("/stream", HttpMode.Stream.Suffix);
        Assert.Equal(Headers.Binary, HttpMode.Stream.ContentType);

        Assert.Equal(16384u, HttpMode.StreamWindow);
        Assert.Equal("application/octet-stream", Headers.Binary);
    }

    [Theory]
    [InlineData("/api/duplex")]
    [InlineData("/api/duplex/")]
    [InlineData("")]
    [InlineData("/")]
    public void should_return_long_poll_path_without_appending_suffix(string path)
    {
        Assert.Equal(path, HttpMode.LongPoll.GetPath(path));
    }

    [Theory]
    [InlineData("", "/events")]
    [InlineData("/", "/events")]
    [InlineData("///", "/events")]
    [InlineData("/api", "/api/events")]
    [InlineData("/api/", "/api/events")]
    [InlineData("/api///", "/api/events")]
    public void should_append_events_suffix_after_trimming_trailing_slashes(
        string path,
        string expectedPath
    )
    {
        Assert.Equal(expectedPath, HttpMode.Events.GetPath(path));
    }

    [Theory]
    [InlineData("", "/stream")]
    [InlineData("/", "/stream")]
    [InlineData("/api/v2", "/api/v2/stream")]
    [InlineData("/api/v2//", "/api/v2/stream")]
    public void should_append_stream_suffix_after_trimming_trailing_slashes(
        string path,
        string expectedPath
    )
    {
        Assert.Equal(expectedPath, HttpMode.Stream.GetPath(path));
    }
}
