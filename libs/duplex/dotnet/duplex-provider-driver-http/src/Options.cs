#nullable enable
using System;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Provider.Driver.Http;

public sealed class ProviderHttpOptions
{
    public ProviderHttpOptions(
        HttpMode mode,
        int maxTransports,
        int maxRequests,
        string path = "/duplex",
        int maxBodyBytes = Records.DefaultLimit,
        int maxBacklogBytes = Records.DefaultLimit,
        int pollMilliseconds = 25000,
        int idleMilliseconds = 60000,
        int heartbeatMilliseconds = 15000,
        string? allowOrigin = null,
        int? preflightSeconds = 600
    )
    {
        Mode = mode ?? throw new ArgumentNullException(nameof(mode));
        if (maxTransports <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxTransports));
        if (maxRequests <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxRequests));
        if (
            string.IsNullOrEmpty(path)
            || path[0] != '/'
            || path.IndexOfAny(new[] { '?', '#', '\\', '\r', '\n', ' ' }) >= 0
        )
            throw new ArgumentException("Expected an absolute request path", nameof(path));
        if (maxBodyBytes <= 0 || maxBodyBytes > int.MaxValue - Records.MaxLength - 4)
            throw new ArgumentOutOfRangeException(nameof(maxBodyBytes));
        if (maxBacklogBytes <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxBacklogBytes));
        if (pollMilliseconds <= 0)
            throw new ArgumentOutOfRangeException(nameof(pollMilliseconds));
        if (idleMilliseconds <= 0)
            throw new ArgumentOutOfRangeException(nameof(idleMilliseconds));
        if (heartbeatMilliseconds <= 0)
            throw new ArgumentOutOfRangeException(nameof(heartbeatMilliseconds));
        if (
            allowOrigin != null
            && allowOrigin != "*"
            && (
                !Uri.TryCreate(allowOrigin, UriKind.Absolute, out var origin)
                || (origin.Scheme != "http" && origin.Scheme != "https")
                || origin.UserInfo.Length != 0
                || !string.Equals(
                    origin.GetLeftPart(UriPartial.Authority),
                    allowOrigin,
                    StringComparison.OrdinalIgnoreCase
                )
            )
        )
            throw new ArgumentException("Expected * or an HTTP(S) origin", nameof(allowOrigin));
        if (preflightSeconds < 0)
            throw new ArgumentOutOfRangeException(nameof(preflightSeconds));
        MaxTransports = maxTransports;
        MaxRequests = maxRequests;
        Path = path;
        DownstreamPath = mode.GetPath(path);
        MaxBodyBytes = maxBodyBytes;
        MaxBacklogBytes = maxBacklogBytes;
        PollMilliseconds = pollMilliseconds;
        IdleMilliseconds = idleMilliseconds;
        HeartbeatMilliseconds = heartbeatMilliseconds;
        AllowOrigin = allowOrigin;
        PreflightSeconds = preflightSeconds;
    }

    public HttpMode Mode { get; }
    public int MaxTransports { get; }
    public int MaxRequests { get; }
    public string Path { get; }
    public string DownstreamPath { get; }
    public int MaxBodyBytes { get; }
    public int MaxBacklogBytes { get; }
    public int PollMilliseconds { get; }
    public int IdleMilliseconds { get; }
    public int HeartbeatMilliseconds { get; }
    public string? AllowOrigin { get; }
    public int? PreflightSeconds { get; }
}
