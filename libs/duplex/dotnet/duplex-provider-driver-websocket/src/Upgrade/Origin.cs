#nullable enable
using System;

namespace Typeport.Duplex.Provider.Driver.WebSocket;

/// <summary>
/// Decides which browser pages can connect. Requests without an <c>Origin</c> header always pass, so it does not
/// authenticate other clients.
/// </summary>
public sealed class OriginPolicy
{
    private readonly Func<string, string?, bool> isAllowed;

    private OriginPolicy(Func<string, string?, bool> isAllowed) => this.isAllowed = isAllowed;

    public static OriginPolicy Any { get; } = new((_, _) => true);

    /// <summary>The authority of <c>Origin</c> must equal the <c>Host</c> header.</summary>
    public static OriginPolicy SameHost { get; } = new(HasSameHost);

    /// <param name="origin">Such as <c>https://example.com</c>, as a browser sends it.</param>
    public static OriginPolicy CreateExact(string origin)
    {
        if (
            !Uri.TryCreate(origin, UriKind.Absolute, out var uri)
            || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps)
            || uri.UserInfo.Length > 0
            || uri.GetLeftPart(UriPartial.Authority) != origin
        )
            throw new ArgumentException("expected an HTTP origin", nameof(origin));
        return new OriginPolicy((value, _) => value == origin);
    }

    public bool Allows(string? origin, string? host) => origin == null || isAllowed(origin, host);

    private static bool HasSameHost(string origin, string? host)
    {
        const string Separator = "://";
        var start = origin.IndexOf(Separator, StringComparison.Ordinal);
        return start > 0
            && !string.IsNullOrEmpty(host)
            && string.Equals(
                origin.Substring(start + Separator.Length),
                host,
                StringComparison.OrdinalIgnoreCase
            );
    }
}
