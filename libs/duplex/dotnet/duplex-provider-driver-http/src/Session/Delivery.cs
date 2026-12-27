#nullable enable
using System;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex.Internal.Provider.Driver.Http;

internal sealed partial class Connection
{
    internal async ValueTask<(byte[][] Records, ulong Last, bool Release)> CollectAsync(
        ulong cursor,
        int timeout,
        bool stream,
        CancellationToken token
    )
    {
        var elapsed = Stopwatch.StartNew();
        while (true)
        {
            token.ThrowIfCancellationRequested();
            Task wait;
            lock (sync)
            {
                if (IsClosed)
                    throw new OperationCanceledException();
                var records = backlog.Collect(cursor);
                // A serialized POST cannot acknowledge later stream input while blocked by this gate.
                const State pausedPost = State.IsPaused | State.IsPosting;
                var release = stream && (state & pausedPost) == pausedPost && cursor > backlog.Ackd;
                var remainingMilliseconds = timeout - elapsed.ElapsedMilliseconds;
                if (records.Length != 0 || release || remainingMilliseconds <= 0)
                    return (records, backlog.Last, release);
                wait = WaitAsync((int)remainingMilliseconds, token);
            }
            await wait.ConfigureAwait(false);
        }
    }

    private async Task WaitAsync(int milliseconds, CancellationToken token)
    {
        var waiter = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        pending.Add(waiter);
        try
        {
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
            timeout.CancelAfter(milliseconds);
            using var subscription = timeout.Token.Register(() => waiter.TrySetResult(false));
            await waiter.Task.ConfigureAwait(false);
            token.ThrowIfCancellationRequested();
        }
        finally
        {
            lock (sync)
                pending.Remove(waiter);
        }
    }

    private void Signal()
    {
        foreach (var waiter in pending)
            waiter.TrySetResult(true);
        pending.Clear();
    }
}
