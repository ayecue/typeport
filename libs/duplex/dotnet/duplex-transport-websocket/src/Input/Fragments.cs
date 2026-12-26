#nullable enable
using System;
using System.Net.WebSockets;

namespace Typeport.Duplex.Internal.IO.WebSocket;

/// <summary>
/// Reassembles one message at a time. Its buffer grows with the received bytes, never beyond the limit and one byte that
/// detects a longer message.
/// </summary>
internal sealed class FragmentBuffer
{
    private const int InitialBytes = 16 * 1024;

    private readonly int maxBytes;
    private readonly int initialBytes;
    private byte[] buffer;
    private long messageBytes;
    private bool isText;

    public FragmentBuffer(int maxBytes)
    {
        this.maxBytes = maxBytes;
        initialBytes = Math.Min(InitialBytes, maxBytes + 1);
        buffer = new byte[initialBytes];
    }

    public int Count { get; private set; }

    /// <summary>True between the first and the final fragment, even if those so far are empty.</summary>
    public bool IsPartial { get; private set; }

    public Memory<byte> GetBuffer()
    {
        if (Count == buffer.Length)
            Array.Resize(ref buffer, (int)Math.Min(buffer.Length * 2L, maxBytes + 1L));
        return buffer.AsMemory(Count);
    }

    /// <summary>Returns false for a message beyond the limit. The bytes of a text message are not retained.</summary>
    public bool TryAdd(ValueWebSocketReceiveResult fragment)
    {
        isText = fragment.MessageType != WebSocketMessageType.Binary;
        IsPartial = true;
        messageBytes += fragment.Count;
        if (messageBytes > maxBytes)
            return false;
        if (!isText)
            Count += fragment.Count;
        return true;
    }

    /// <summary>Ends the message. Returns null for a text message, which is not part of the protocol.</summary>
    public byte[]? Take()
    {
        var record = isText ? null : buffer.AsSpan(0, Count).ToArray();
        // A long message must not retain its buffer until the connection ends.
        if (buffer.Length > initialBytes)
            buffer = new byte[initialBytes];
        Count = 0;
        messageBytes = 0;
        IsPartial = false;
        return record;
    }
}
