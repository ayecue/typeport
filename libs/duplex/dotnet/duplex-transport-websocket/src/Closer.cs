#nullable enable
using System;
using System.Net.WebSockets;
using System.Threading;
using System.Threading.Tasks;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.Internal.IO.WebSocket;

/// <summary>Releases the socket once, away from the calling thread, which may own a hub.</summary>
internal sealed class SocketCloser
{
    private const int CloseLimitMilliseconds = 5000;

    private readonly Socket socket;
    private readonly TaskCompletionSource<bool> completion = new(
        TaskCreationOptions.RunContinuationsAsynchronously
    );

    public SocketCloser(Socket socket) => this.socket = socket;

    public Task Completion => completion.Task;

    public void Abort() => _ = Task.Run(() => Release(isClosed: false));

    /// <summary>
    /// Sends a Close frame after the pending write and waits for the peer's, for up to 5 seconds in total. Releasing the
    /// socket with unread input could reset the connection before the peer has read the final record.
    /// </summary>
    /// <param name="write">Completes once no write can overlap the Close frame.</param>
    /// <param name="read">Completes once no other read is pending.</param>
    public void Close(Task write, Task read) => _ = Task.Run(() => CloseAsync(write, read));

    private async Task CloseAsync(Task write, Task read)
    {
        using var limit = new CancellationTokenSource();
        var handshake = RunHandshakeAsync(write, read);
        var delay = Task.Delay(CloseLimitMilliseconds, limit.Token);
        var isClosed =
            await Task.WhenAny(handshake, delay).ConfigureAwait(false) == handshake
            && await handshake.ConfigureAwait(false);
        limit.Cancel();
        Release(isClosed);
    }

    private async Task<bool> RunHandshakeAsync(Task write, Task read)
    {
        try
        {
            await write.ConfigureAwait(false);
            if (socket.State == WebSocketState.Open || socket.State == WebSocketState.CloseReceived)
                await socket
                    .CloseOutputAsync(
                        WebSocketCloseStatus.NormalClosure,
                        null,
                        CancellationToken.None
                    )
                    .ConfigureAwait(false);
            await read.ConfigureAwait(false);
            await ReadRemainderAsync().ConfigureAwait(false);
            return true;
        }
        catch (Exception)
        {
            // The transport has ended already, so a failed handshake only skips the orderly release.
            return false;
        }
    }

    private async Task ReadRemainderAsync()
    {
        var bytes = new byte[4096];
        while (socket.State == WebSocketState.CloseSent)
        {
            var result = await socket
                .ReceiveAsync(new Memory<byte>(bytes), CancellationToken.None)
                .ConfigureAwait(false);
            if (result.MessageType == WebSocketMessageType.Close)
                return;
        }
    }

    private void Release(bool isClosed)
    {
        try
        {
            if (!isClosed)
                socket.Abort();
        }
        catch (Exception)
        {
            // A custom socket can throw any exception, and must still be disposed.
        }
        try
        {
            socket.Dispose();
        }
        catch (Exception)
        {
            // The connection has ended.
        }
        completion.TrySetResult(true);
    }
}
