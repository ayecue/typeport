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
            if (value)
                state |= State.IsPaused;
            else
                state &= ~State.IsPaused;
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
            if ((state & (State.IsPosting | State.IsClosed)) != 0)
                return false;
            state |= State.IsPosting;
            Signal();
        }
        try
        {
            const State readBlockers = State.IsPaused | State.IsClosed;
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
                        wait =
                            (state & readBlockers) == State.IsPaused
                                ? WaitAsync(Timeout.Infinite, token)
                                : null;
                    if (wait != null)
                        await wait.ConfigureAwait(false);
                    await RunAsync(
                            hub,
                            () =>
                            {
                                IDriverReceiver? target;
                                lock (sync)
                                {
                                    if ((state & readBlockers) != 0)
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
                state &= ~State.IsPosting;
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
        var completionSource = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        using var cancel = token.Register(() => completionSource.TrySetCanceled());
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
                    completionSource.TrySetException(error);
                }
                finally
                {
                    // Application callback failures propagate on the hub without invalidating the HTTP session.
                    completionSource.TrySetResult(true);
                }
            })
        )
            throw new OperationCanceledException();
        await completionSource.Task.ConfigureAwait(false);
    }
}
