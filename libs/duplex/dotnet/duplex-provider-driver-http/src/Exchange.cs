#nullable enable
namespace Typeport.Duplex.Provider.Driver.Http;

/// <summary>One host-owned request. The host supplies the path without query, and completes the response when handling returns.</summary>
public abstract class HttpExchange
{
    public abstract string Method { get; }
    public abstract string Path { get; }
    public abstract string? GetHeader(string name);
    public abstract long? ContentLength { get; }
    public abstract System.IO.Stream Input { get; }
    public abstract System.IO.Stream Output { get; }
    public abstract bool ResponseStarted { get; }
    public abstract int StatusCode { set; }
    public abstract void SetHeader(string name, string value);
}
