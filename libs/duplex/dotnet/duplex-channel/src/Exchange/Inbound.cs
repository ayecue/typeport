#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal abstract class Inbound : ExchangeEntry, IInboundRequest
{
    private readonly CancellationTokenSource cancellation = new();
    private readonly ResponseTerminal terminal;
    private bool streamEnd;
    private bool returned;
    private ChannelException? overrun;

    protected Inbound(
        ExchangeStore store,
        MessageType type,
        uint id,
        MessageType? remoteType = null
    )
        : base(store, type)
    {
        Id = id;
        RemoteType = remoteType ?? type;
        Cancellation = cancellation.Token;
        terminal = new ResponseTerminal(this);
    }

    public MessageType RemoteType { get; }
    public CancellationToken Cancellation { get; }
    public bool IsResponding { get; private set; }
    public override bool CanWrite => IsResponding && !IsEnded && Store.IsWritable;
    public bool CanRespond => CanWrite && !returned;

    /// <summary>Still true after an overrun ended the request, until its reader has the items accepted before.</summary>
    protected bool CanReceive => overrun != null || CanRespond;
    protected virtual bool NeedsCompletionError => true;
    protected abstract ReceiveWindow? Window { get; }
    protected abstract void Read(Frame frame);
    protected abstract void StopOutput(Exception error);
    protected abstract void FailInput(Exception error);
    public abstract void Grant(uint amount);
    public abstract bool NeedsStart();
    public abstract IRequestContext<R> GetContext<R>();
    public abstract IStreamReader<I, E> GetReader<I, E>();
    public abstract IResponseWriter<S, O> GetWriter<S, O>();

    public void Dispatch(BodyReader reader, BinaryReader body, Router router)
    {
        if (IsEnded || !Store.IsWritable)
            return;
        if (RemoteType.Since > Store.Session!.Protocol.Minor)
        {
            Reject(ErrorCode.UnsupportedVersion);
            return;
        }
        if (!Store.TryStart())
        {
            Reject(ErrorCode.Overload);
            return;
        }
        IsResponding = true;
        Message message;
        var depth = CallbackScope.Depth;
        try
        {
            if (Store.Session.Migration is { } migration)
            {
                var raw = reader.Read(Store.Session.OlderCodec!, RemoteType, body);
                var intercepted = migration.InterceptInbound(RemoteType, raw);
                if (intercepted.Kind != InterceptOutcomeKind.Pass)
                {
                    if (!CanWrite)
                        return;
                    ApplyIntercept(intercepted);
                    return;
                }
                message = migration.ConvertInboundMessage(RemoteType, raw);
            }
            else
            {
                message = reader.Read(Type, body);
            }
        }
        catch (Exception error) when (CallbackScope.Depth == depth)
        {
            Reject(error, ErrorCode.MalformedMessage);
            return;
        }
        catch (Exception error)
        {
            HandleCallbackFailure(error);
            return;
        }
        if (!CanWrite)
            return;
        try
        {
            Window?.Grant();
        }
        catch (Exception error)
        {
            HandleCallbackFailure(error);
            return;
        }
        if (!CanWrite)
            return;
        object? result;
        try
        {
            var dispatch = router.DispatchAsync(message, this);
            if (!dispatch.IsCompleted)
            {
                _ = AwaitHandler(dispatch);
                return;
            }
            result = dispatch.GetAwaiter().GetResult();
        }
        catch (Exception error)
        {
            Reject(error, ErrorCode.HandlerFailure);
            return;
        }
        Respond(result);
    }

    private void ApplyIntercept(InterceptResult intercepted)
    {
        switch (intercepted.Kind)
        {
            case InterceptOutcomeKind.Handled:
                Complete();
                break;
            case InterceptOutcomeKind.Reject:
                Reject(intercepted.ErrorCode);
                break;
            case InterceptOutcomeKind.RespondEnd:
                terminal.SendIntercepted(intercepted.Value, failure: false);
                break;
            case InterceptOutcomeKind.RespondFailure:
                terminal.SendIntercepted(intercepted.Value, failure: true);
                break;
            case InterceptOutcomeKind.RespondStream:
                terminal.SendInterceptedStream(
                    intercepted.Start,
                    intercepted.Items,
                    intercepted.Value
                );
                break;
        }
    }

    // Its posts complete an accepted request, so they may still run while the hub stops.
    private async Task AwaitHandler(ValueTask<object?> dispatch)
    {
        object? result;
        try
        {
            result = await dispatch.ConfigureAwait(false);
        }
        catch (Exception error)
        {
            Store.Hub.Post(() => Reject(error, ErrorCode.HandlerFailure));
            return;
        }
        Store.Hub.Post(() => Respond(result));
    }

    private void Respond(object? result)
    {
        if (!CanWrite)
            return;
        returned = true;
        Window?.Close();
        terminal.Send(result);
    }

    public void Receive(EndpointDispatch dispatch, Frame frame, PooledBuffer? lease = null)
    {
        if (IsEnded || returned || streamEnd || overrun != null || Window == null)
            return;
        if (frame.Kind == FrameKind.MessageEnd)
        {
            streamEnd = true;
            if (IsResponding)
                Window.Close();
        }
        else if (frame.Kind == FrameKind.MessageItems)
        {
            var maxItem = ReceiveWindow.MeasureMaxPackedItem(frame.Body!, frame.Count);
            if (!Window.TryReceiveItems(frame.Count, maxItem))
            {
                RejectOverrun(dispatch);
                return;
            }
        }
        else if (!Window.TryReceive((uint)frame.Body!.UnreadLength))
        {
            RejectOverrun(dispatch);
            return;
        }
        dispatch.Enqueue(() => Deliver(frame), frame, lease);
        RecordActivity();
    }

    // The peer learns of the overrun immediately. A started handler first reads the items accepted before it.
    private void RejectOverrun(EndpointDispatch dispatch)
    {
        if (IsResponding)
        {
            overrun = ChannelException.CreateRejection(ErrorCode.Overload);
            Store.AddDraining(this);
            dispatch.Enqueue(FinishDraining);
        }
        Reject(ErrorCode.Overload);
    }

    public void FinishDraining()
    {
        if (overrun is not ChannelException error)
            return;
        overrun = null;
        Store.RemoveDraining(this);
        FailInput(error);
    }

    private void Deliver(Frame frame)
    {
        if (!CanReceive)
            return;
        var depth = CallbackScope.Depth;
        try
        {
            Read(frame);
        }
        catch (Exception error) when (CallbackScope.Depth == depth)
        {
            Reject(error, ErrorCode.MalformedMessage);
            FinishDraining();
        }
        catch (Exception error)
        {
            HandleCallbackFailure(error);
        }
    }

    // Both a codec and a capacity check can run callbacks on another channel.
    private void HandleCallbackFailure(Exception error)
    {
        var failure = new CallbackFailure();
        failure.Add(error);
        failure.Invoke(() => Reject(ErrorCode.HandlerFailure));
        FinishDraining();
        failure.ThrowOnFailure();
    }

    public void Reject(Exception error, ErrorCode fallback)
    {
        if (ChannelException.ConvertError(error) is ChannelException rejection)
            Reject(rejection.Code, rejection.Violation);
        else
            Reject(error is UnhandledRequestException ? ErrorCode.UnhandledMessage : fallback);
    }

    public override void Expire() => Reject(ErrorCode.Timeout);

    public void Reject(ErrorCode code, Violation? violation = null)
    {
        if (IsEnded || !Store.IsWritable)
            return;
        End();
        try
        {
            Store.Sender.Reject(Store.Lifecycle, Store.Session!, Id, code, violation);
        }
        finally
        {
            Store.Deadlines.Remove(this);
            Abort(
                violation == null
                    ? ChannelException.CreateRejection(code)
                    : ChannelException.CreateInvalid(violation)
            );
        }
    }

    private void End()
    {
        SetEnded();
        Store.Remove(this);
        if (!IsResponding)
            Store.Lifecycle.ResumeDispatch();
        terminal.Withdraw();
        Window?.Close();
    }

    public void Complete()
    {
        End();
        Store.Deadlines.Remove(this);
        if (NeedsCompletionError)
        {
            var error = ChannelException.CreateRejection(ErrorCode.Cancellation);
            StopOutput(error);
            FailInput(error);
        }
        cancellation.Dispose();
    }

    public override void Close(Exception error)
    {
        if (IsEnded)
            return;
        SetEnded();
        terminal.Withdraw();
        Abort(error);
    }

    private void Abort(Exception error)
    {
        StopOutput(error);
        if (overrun == null)
            FailInput(error);
        try
        {
            cancellation.Cancel();
        }
        catch (AggregateException)
        {
            // Handler cancellation callbacks cannot undo a claimed terminal outcome.
        }
        finally
        {
            cancellation.Dispose();
        }
    }
}
