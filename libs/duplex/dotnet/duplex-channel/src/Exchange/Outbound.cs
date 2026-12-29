#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

internal abstract class Outbound : ExchangeEntry, IDisposable
{
    private readonly CancellationToken cancellation;
    private CancellationTokenRegistration registration;
    private int cancellationFlag;
    private Obligation? cancel;
    private bool terminal;
    private bool stopped;
    private bool receivedStart;

    protected Outbound(ExchangeStore store, MessageType type, CancellationToken cancellation)
        : base(store, type)
    {
        this.cancellation = cancellation;
    }

    public LinkedListNode<QueuedMessage>? Queued { get; set; }
    public bool IsCommitted { get; private set; }
    public override bool CanWrite =>
        IsCommitted
        && !terminal
        && !IsEnded
        && !stopped
        && Volatile.Read(ref cancellationFlag) == 0
        && Store.IsWritable;
    protected virtual bool HasOpenWriter => true;
    protected abstract ReceiveWindow? Window { get; }
    protected abstract void Deliver(Frame frame);
    protected abstract void Fail(Exception error);
    public abstract void StopWriter(Exception error);
    public abstract void Grant(uint amount);

    public void StartRequest(Message message, SendDescription description, long generation)
    {
        try
        {
            var lifecycle = Store.Lifecycle;
            if (
                generation != lifecycle.Generation
                || lifecycle.GetEndReason() != null
                || Store.IsClosed
            )
                throw ChannelException.CreateChannelEnd(
                    lifecycle.GetEndReason() ?? ErrorCode.ClosedChannel
                );
            cancellation.ThrowIfCancellationRequested();
            Id = Store.Reserve(this);
            if (cancellation.CanBeCanceled)
            {
                registration = cancellation.Register(
                    static state => ((Outbound)state!).Dispose(),
                    this
                );
                if (IsEnded)
                {
                    registration.Dispose();
                    return;
                }
            }
            Store.Sender.Send(lifecycle, Store.Session, Type, description, message, this);
        }
        catch (Exception error) when (!IsCommitted)
        {
            FailBeforeCommit(ChannelException.ConvertError(error));
        }
    }

    public void Commit(FrameTransaction frame)
    {
        if (IsEnded)
            return;
        if (cancellation.IsCancellationRequested || Volatile.Read(ref cancellationFlag) != 0)
        {
            CancelLocal();
            return;
        }
        frame.CommitStorage();
        IsCommitted = true;
        try
        {
            frame.ScheduleFlush();
        }
        finally
        {
            if (CanWrite)
                RecordActivity();
            if (CanWrite)
                Window?.Grant();
            if (CanWrite)
                Grant(0);
        }
    }

    public void FailBeforeCommit(Exception error)
    {
        if (IsEnded || IsCommitted)
            return;
        if (error is ChannelException exception)
            Store.Lifecycle.Monitor?.CountOverload(exception);
        Store.Remove(this);
        Close(error);
    }

    public void Dispose()
    {
        if (Interlocked.Exchange(ref cancellationFlag, 1) != 0)
            return;
        if (Store.Hub.IsCurrent)
            CancelLocal();
        else
            Store.Hub.Post(CancelLocal);
    }

    private void CancelLocal()
    {
        if (!terminal && !Store.IsClosed && Store.Lifecycle.GetEndReason() == null)
            Cancel(new OperationCanceledException(cancellation));
    }

    public override void Expire()
    {
        if (CanWrite)
            Cancel(ChannelException.CreateRejection(ErrorCode.Timeout));
    }

    public void CancelOversizedResponse()
    {
        // A terminal reply can already be waiting for earlier fragments to finish.
        if (terminal || IsEnded || stopped)
            return;
        var error = ChannelException.CreateRejection(ErrorCode.Overload);
        Store.Lifecycle.Monitor?.CountOverload(error);
        Cancel(error);
    }

    public void Cancel(Exception error)
    {
        if (IsEnded)
            return;
        if (!IsCommitted)
        {
            Queued?.List?.Remove(Queued);
            Queued = null;
            FailBeforeCommit(error);
            return;
        }
        if (terminal)
            Store.Remove(this);
        Close(error);
        if (!terminal && Store.IsWritable)
            (cancel = new Obligation(this, FrameKind.Cancel)).Request();
    }

    public override void Close(Exception error)
    {
        if (IsEnded)
            return;
        SetEnded();
        Queued = null;
        registration.Dispose();
        Store.Deadlines.Remove(this);
        StopWriter(error);
        Fail(error);
    }

    public void Receive(EndpointDispatch dispatch, Frame frame, PooledBuffer? lease = null)
    {
        if (terminal)
            return;
        if (frame.Kind == FrameKind.ResponseEnd || frame.Kind == FrameKind.Failure)
        {
            terminal = true;
            cancel?.Discard();
            Window?.Close();
            registration.Dispose();
            SuspendTimeout();
            if (IsEnded)
            {
                Store.Remove(this);
                return;
            }
        }
        else
        {
            if (IsEnded || stopped)
                return;
            if (frame.Code == null)
            {
                // As in the TypeScript binary codec, the payload of an undeclared segment stays unread.
                if (Window == null && frame.Body!.UnreadLength == 0)
                    return;
                if (Window == null || (frame.Kind == FrameKind.ResponseStart) == receivedStart)
                    frame.Code = ErrorCode.MalformedMessage;
                else if (frame.Kind == FrameKind.ResponseStart)
                    receivedStart = true;
                else if (frame.Kind == FrameKind.ResponseItems)
                {
                    var maxItem = ReceiveWindow.MeasureMaxPackedItem(frame.Body!, frame.Count);
                    if (!Window.TryReceiveItems(frame.Count, maxItem))
                        frame.Code = ErrorCode.Overload;
                }
                else if (!Window.TryReceive((uint)frame.Body!.UnreadLength))
                    frame.Code = ErrorCode.Overload;
            }
            if (frame.Code != null)
            {
                stopped = true;
                Window?.Close();
                SuspendTimeout();
            }
        }
        Store.Session!.PendingDeliveries++;
        dispatch.Enqueue(() => Settle(frame), frame, lease);
        if (!terminal)
            RecordActivity();
    }

    private void Settle(Frame frame)
    {
        try
        {
            Process(frame);
        }
        finally
        {
            Store.Session!.PendingDeliveries--;
        }
    }

    private void Process(Frame frame)
    {
        if (IsEnded || Store.IsClosed)
            return;
        var depth = CallbackScope.Depth;
        try
        {
            if (frame.Code is ErrorCode code)
            {
                var rejection =
                    frame.Violation == null
                        ? ChannelException.CreateRejection(code)
                        : ChannelException.CreateInvalid(frame.Violation);
                if (!frame.IsPeerRejection)
                    Store.Lifecycle.Monitor?.CountOverload(rejection);
                Cancel(rejection);
                return;
            }
            Deliver(frame);
        }
        catch (Exception error) when (CallbackScope.Depth == depth)
        {
            var failure =
                ChannelException.ConvertError(error) as ChannelException
                ?? ChannelException.CreateRejection(ErrorCode.MalformedMessage);
            Cancel(failure);
        }
        catch (Exception error)
        {
            // A codec can run callbacks of any channel. The peer isn't at fault, but this segment can't be delivered.
            var failure = new CallbackFailure();
            failure.Add(error);
            failure.Invoke(() =>
                Cancel(ChannelException.CreateRejection(ErrorCode.HandlerFailure))
            );
            failure.ThrowOnFailure();
        }
    }

    protected void Complete()
    {
        SetEnded();
        Store.Remove(this);
        if (HasOpenWriter)
            StopWriter(ChannelException.CreateChannelEnd(ErrorCode.ClosedChannel));
    }
}
