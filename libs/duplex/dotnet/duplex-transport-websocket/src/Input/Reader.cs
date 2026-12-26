#nullable enable
using System;
using System.Net.WebSockets;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.WebSocket;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.Internal.IO.WebSocket;

/// <summary>Reads messages on the thread pool and posts them to the hub in order, within the limits of its gate.</summary>
internal sealed class RecordReader
{
    private readonly Socket socket;
    private readonly FragmentBuffer fragments;
    private readonly Action handleEndOfStream;
    private readonly Action<ErrorCode, FailureCategory> handleFailure;
    private readonly InputGate gate = new();
    private readonly TaskCompletionSource<bool> completion = new(
        TaskCreationOptions.RunContinuationsAsynchronously
    );
    private volatile bool isStarted;

    /// <summary>Calls at most one of the two callbacks, away from the hub.</summary>
    public RecordReader(
        Socket socket,
        WebSocketLimits limits,
        Action handleEndOfStream,
        Action<ErrorCode, FailureCategory> handleFailure
    )
    {
        this.socket = socket;
        this.handleEndOfStream = handleEndOfStream;
        this.handleFailure = handleFailure;
        fragments = new FragmentBuffer(limits.MaxBatchBytes);
    }

    /// <summary>Completes once no read is pending.</summary>
    public Task Completion => isStarted ? completion.Task : Task.CompletedTask;

    public void Start(IDriverReceiver receiver)
    {
        isStarted = true;
        _ = Task.Run(() => ReadAsync(receiver));
    }

    public void SetPause(bool value) => gate.SetPause(value);

    /// <summary>Starts no further read. The hub still receives the records already posted.</summary>
    public void Close() => gate.Close();

    private async Task ReadAsync(IDriverReceiver receiver)
    {
        try
        {
            while (await gate.WaitForCapacityAsync(fragments.Count).ConfigureAwait(false))
                if (!await ReadFragmentAsync(receiver).ConfigureAwait(false))
                    break;
        }
        catch (Exception)
        {
            // A custom socket can throw any exception.
            handleFailure(ErrorCode.ConnectionLoss, FailureCategory.Read);
        }
        finally
        {
            completion.TrySetResult(true);
        }
    }

    private async ValueTask<bool> ReadFragmentAsync(IDriverReceiver receiver)
    {
        var fragment = await socket
            .ReceiveAsync(fragments.GetBuffer(), CancellationToken.None)
            .ConfigureAwait(false);
        if (fragment.MessageType == WebSocketMessageType.Close)
        {
            if (fragments.IsPartial)
                handleFailure(ErrorCode.ConnectionLoss, FailureCategory.Framing);
            else if (await gate.WaitForCapacityAsync(0).ConfigureAwait(false))
                handleEndOfStream();
            return false;
        }
        if (!fragments.TryAdd(fragment))
        {
            handleFailure(ErrorCode.Overload, FailureCategory.Framing);
            return false;
        }
        if (!fragment.EndOfMessage)
            return true;
        var record = fragments.Take();
        return record == null || await PostAsync(receiver, record).ConfigureAwait(false);
    }

    private async ValueTask<bool> PostAsync(IDriverReceiver receiver, byte[] record)
    {
        // The transport can pause while the read is pending.
        if (!await gate.ReserveAsync(record.Length).ConfigureAwait(false))
            return false;
        if (receiver.Hub.Post(() => Receive(receiver, record)))
            return true;
        gate.Release(record.Length);
        return false;
    }

    private void Receive(IDriverReceiver receiver, byte[] record)
    {
        try
        {
            receiver.Receive(record);
        }
        finally
        {
            gate.Release(record.Length);
        }
    }
}
