using System.Net.WebSockets;
using System.Threading.Channels;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.IO.WebSocket.Tests.Support;

/// <summary>A socket whose peer is the test.</summary>
internal sealed class FakeSocket : Socket
{
    /// <summary>Fits the space the reader offers, whose size is a multiple of it.</summary>
    private const int FragmentLength = 4096;
    public const int LargeRecordLength = 25 * FragmentLength;

    private readonly Channel<Fragment> input = Channel.CreateUnbounded<Fragment>();
    private readonly List<byte[]> sentRecords = [];
    private WebSocketState state = WebSocketState.Open;
    private int receiveCount;
    private int maxSpace;

    public override WebSocketCloseStatus? CloseStatus => null;

    public override string? CloseStatusDescription => null;

    public override string? SubProtocol => null;

    public override WebSocketState State => state;

    /// <summary>Returns the task of each send. Sends complete synchronously by default.</summary>
    public Func<Task> HandleSend { get; set; } = () => Task.CompletedTask;

    public int ReceiveCount => Volatile.Read(ref receiveCount);

    public int MaxSpace => Volatile.Read(ref maxSpace);

    public int CloseCount { get; private set; }

    public bool IsAborted { get; private set; }

    public bool IsDisposed { get; private set; }

    public byte[][] GetSentRecords()
    {
        lock (sentRecords)
        {
            return [.. sentRecords];
        }
    }

    public void Add(
        byte[] bytes,
        bool isEnd = true,
        WebSocketMessageType type = WebSocketMessageType.Binary
    ) => input.Writer.TryWrite(new Fragment(bytes, isEnd, type));

    public void AddLargeRecord()
    {
        for (var length = FragmentLength; length <= LargeRecordLength; length += FragmentLength)
            Add(new byte[FragmentLength], isEnd: length == LargeRecordLength);
    }

    public void AddClose() => Add([], type: WebSocketMessageType.Close);

    public void FailReads() => input.Writer.TryComplete(new WebSocketException("read"));

    public override async ValueTask<ValueWebSocketReceiveResult> ReceiveAsync(
        Memory<byte> buffer,
        CancellationToken cancellationToken
    )
    {
        Interlocked.Increment(ref receiveCount);
        maxSpace = Math.Max(maxSpace, buffer.Length);
        var fragment = await input.Reader.ReadAsync(cancellationToken);
        if (fragment.Type == WebSocketMessageType.Close)
            state =
                state == WebSocketState.CloseSent
                    ? WebSocketState.Closed
                    : WebSocketState.CloseReceived;
        fragment.Bytes.CopyTo(buffer);
        return new(fragment.Bytes.Length, fragment.Type, fragment.IsEnd);
    }

    public override async ValueTask SendAsync(
        ReadOnlyMemory<byte> buffer,
        WebSocketMessageType messageType,
        bool endOfMessage,
        CancellationToken cancellationToken
    )
    {
        Assert.Equal(WebSocketMessageType.Binary, messageType);
        Assert.True(endOfMessage);
        lock (sentRecords)
        {
            sentRecords.Add(buffer.ToArray());
        }
        await HandleSend();
    }

    public override Task CloseOutputAsync(
        WebSocketCloseStatus closeStatus,
        string? statusDescription,
        CancellationToken cancellationToken
    )
    {
        CloseCount++;
        state =
            state == WebSocketState.CloseReceived
                ? WebSocketState.Closed
                : WebSocketState.CloseSent;
        return Task.CompletedTask;
    }

    public override void Abort()
    {
        IsAborted = true;
        state = WebSocketState.Aborted;
        input.Writer.TryComplete(new WebSocketException("aborted"));
    }

    public override void Dispose() => IsDisposed = true;

    public override Task CloseAsync(
        WebSocketCloseStatus closeStatus,
        string? statusDescription,
        CancellationToken cancellationToken
    ) => throw new NotSupportedException();

    public override Task<WebSocketReceiveResult> ReceiveAsync(
        ArraySegment<byte> buffer,
        CancellationToken cancellationToken
    ) => throw new NotSupportedException();

    public override Task SendAsync(
        ArraySegment<byte> buffer,
        WebSocketMessageType messageType,
        bool endOfMessage,
        CancellationToken cancellationToken
    ) => throw new NotSupportedException();

    private sealed record Fragment(byte[] Bytes, bool IsEnd, WebSocketMessageType Type);
}
