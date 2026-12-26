#nullable enable
using System;
using System.Net;

namespace Typeport.Duplex.Provider.Driver.WebSocket;

/// <summary>Checks a request before its upgrade. Any host can use it, such as an <c>HttpListener</c>.</summary>
public sealed class UpgradePolicy
{
    /// <param name="path">The full path of the request, without a query.</param>
    public UpgradePolicy(string path, OriginPolicy origin)
    {
        if (path == null || !path.StartsWith("/") || path.IndexOfAny(new[] { '?', '#' }) >= 0)
            throw new ArgumentException(
                "expected an absolute path without query or fragment",
                nameof(path)
            );
        Path = path;
        Origin = origin ?? throw new ArgumentNullException(nameof(origin));
    }

    public string Path { get; }

    public OriginPolicy Origin { get; }

    /// <summary>Returns the status that refuses the request, or null to accept it.</summary>
    public HttpStatusCode? FindRefusal(string path, string? origin, string? host)
    {
        if (path != Path)
            return HttpStatusCode.NotFound;
        return Origin.Allows(origin, host) ? null : HttpStatusCode.Forbidden;
    }
}
