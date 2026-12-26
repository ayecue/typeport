#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Internal.Provider.Driver.Http;

internal sealed partial class Connection
{
    void IReadControl.PauseReading() => SetPause(true);

    void IReadControl.ResumeReading() => SetPause(false);

    private void SetPause(bool value)
    {
        lock (sync)
        {
            paused = value;
            Signal();
        }
    }

    internal async Task<bool> ReceiveAsync(
        Hub hub,
        ArraySegment<byte> body,
        CancellationToken token
    )
    {
        // A cursor-only POST is independent of the receive gate.
        if (body.Count == 0)
            return true;
        lock (sync)
        {
            if (posting || closed)
                return false;
            posting = true;
            Signal();
        }
        try
        {
            var end = body.Offset + body.Count;
            for (var offset = body.Offset; offset < end; )
            {
                var batch = Records.ReadBatch(body.Array!, offset, end);
                var delivered = false;
                while (!delivered)
                {
                    token.ThrowIfCancellationRequested();
                    Task? wait;
                    lock (sync)
                        wait = paused && !closed ? WaitAsync(Timeout.Infinite, token) : null;
                    if (wait != null)
                        await wait.ConfigureAwait(false);
                    await RunAsync(
                            hub,
                            () =>
                            {
                                IDriverReceiver? target;
                                lock (sync)
                                {
                                    if (paused || closed)
                                        return;
                                    target = receiver;
                                }
                                delivered = true;
                                target!.Receive(batch.ToArray());
                            },
                            token,
                            reportOnHub: true
                        )
                        .ConfigureAwait(false);
                }
                offset = batch.Offset + batch.Count;
            }
            return true;
        }
        finally
        {
            lock (sync)
            {
                posting = false;
                Signal();
            }
        }
    }

    internal static async Task RunAsync(
        Hub hub,
        Action action,
        CancellationToken token,
        bool reportOnHub = false
    )
    {
        var done = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        using var cancel = token.Register(() => done.TrySetCanceled());
        if (
            !hub.Post(() =>
            {
                if (token.IsCancellationRequested)
                    return;
                try
                {
                    action();
                }
                catch (Exception error) when (!reportOnHub)
                {
                    done.TrySetException(error);
                }
                finally
                {
                    // Application callback failures propagate on the hub without invalidating the HTTP session.
                    done.TrySetResult(true);
                }
            })
        )
            throw new OperationCanceledException();
        await done.Task.ConfigureAwait(false);
    }
}
