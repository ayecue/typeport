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
                if (closed)
                    throw new OperationCanceledException();
                var records = backlog.Collect(cursor);
                // A serialized POST cannot acknowledge later stream input while blocked by this gate.
                var release = stream && paused && posting && cursor > backlog.Acknowledged;
                var remaining = timeout - elapsed.ElapsedMilliseconds;
                if (records.Length != 0 || release || remaining <= 0)
                    return (records, backlog.Last, release);
                wait = WaitAsync((int)remaining, token);
            }
            await wait.ConfigureAwait(false);
        }
    }

    private async Task WaitAsync(int milliseconds, CancellationToken token)
    {
        var waiter = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        waiting.Add(waiter);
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
                waiting.Remove(waiter);
        }
    }

    private void Signal()
    {
        foreach (var waiter in waiting)
            waiter.TrySetResult(true);
        waiting.Clear();
    }
}
