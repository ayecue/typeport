#nullable enable
using System;

namespace Typeport.Duplex.IO.WebSocket;

public sealed class WebSocketLimits
{
    public const int DefaultBytes = 16 * 1024 * 1024;

    /// <summary>The limit on an array, less the byte that detects a longer message.</summary>
    private const int MaxArrayBytes = 0x7fffffc7 - 1;

    /// <param name="maxBatchBytes">A longer incoming message ends the transport with <c>Overload</c>.</param>
    /// <param name="maxPendingBytes">
    /// A longer outgoing record, including its protection bytes, ends the transport with <c>Overload</c>.
    /// </param>
    public WebSocketLimits(int maxBatchBytes = DefaultBytes, int maxPendingBytes = DefaultBytes)
    {
        if (maxBatchBytes < 1 || maxBatchBytes > MaxArrayBytes)
            throw new ArgumentOutOfRangeException(nameof(maxBatchBytes));
        if (maxPendingBytes < 1)
            throw new ArgumentOutOfRangeException(nameof(maxPendingBytes));
        MaxBatchBytes = maxBatchBytes;
        MaxPendingBytes = maxPendingBytes;
    }

    public int MaxBatchBytes { get; }

    public int MaxPendingBytes { get; }
}
