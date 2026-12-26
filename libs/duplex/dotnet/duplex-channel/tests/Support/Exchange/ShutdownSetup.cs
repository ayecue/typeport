using System.Runtime.CompilerServices;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

internal static class ShutdownSetup
{
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(5);

    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static WeakReference AbandonChannel(Hub hub)
    {
        var peers = new Peers(hub, new Handlers());
        peers.Connect();
        var completed = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        hub.RunReadyWork();
        Assert.True(completed.IsCompletedSuccessfully);
        peers.Caller.Remote = null;
        using var cancel = new CancellationTokenSource();
        var cancelled = peers.UserChannel.AddAsync(new Add(1, 2), cancel.Token);
        hub.RunReadyWork();
        cancel.Cancel();
        hub.RunReadyWork();
        Assert.True(cancelled.IsCanceled);
        return new WeakReference(peers.UserChannel);
    }

    internal static async Task<Peers> ConnectAsync(
        Hub hub,
        bool isDedicated,
        Handlers? handlers = null
    )
    {
        handlers ??= new Handlers();
        if (!isDedicated)
        {
            var peers = new Peers(hub, handlers);
            peers.Connect();
            return peers;
        }
        hub.Start();
        var connected = new TaskCompletionSource<Peers>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        hub.Post(() =>
        {
            var peers = new Peers(hub, handlers);
            peers.UserChannel.OnAck += _ => connected.SetResult(peers);
        });
        return await connected.Task.WaitAsync(WaitLimit, Token);
    }

    internal static async Task RunAsync(Hub hub, bool isDedicated, Action task)
    {
        if (!isDedicated)
        {
            task();
            hub.RunReadyWork();
            return;
        }
        var completion = new TaskCompletionSource(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        hub.Post(() =>
        {
            task();
            completion.SetResult();
        });
        await completion.Task.WaitAsync(WaitLimit, Token);
    }

    internal static void RunOnWorker(Action task)
    {
        var worker = new Thread(() => task());
        worker.Start();
        Assert.True(worker.Join(WaitLimit));
    }

    internal static async Task VerifyEndAsync(Task task)
    {
        var error = await Record.ExceptionAsync(() => task.WaitAsync(WaitLimit, Token));
        Assert.True(
            error is ChannelException or OperationCanceledException,
            $"Expected a closed or cancelled operation, got {error?.GetType().Name ?? "success"}"
        );
    }
}
