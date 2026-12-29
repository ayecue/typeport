#nullable enable
namespace Typeport.Duplex.IO.Http;

public sealed class HttpMode
{
    public static HttpMode LongPoll { get; } = new("http", "", Headers.Binary);
    public static HttpMode Events { get; } = new("sse", "/events", "text/event-stream");
    public static HttpMode Stream { get; } = new("http_stream", "/stream", Headers.Binary);
    public const uint StreamWindow = 16384;

    private HttpMode(string name, string suffix, string contentType)
    {
        Name = name;
        Suffix = suffix;
        ContentType = contentType;
    }

    public string Name { get; }
    public string Suffix { get; }
    public string ContentType { get; }

    public string GetPath(string path) => this == LongPoll ? path : path.TrimEnd('/') + Suffix;
}
