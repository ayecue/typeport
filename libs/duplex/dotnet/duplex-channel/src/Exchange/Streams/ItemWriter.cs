#nullable enable
using System;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ItemWriter<I, E> : WriteWork, IStreamWriter<I, E>, IResponseWriter<E, I>
{
    private readonly StreamType stream;
    private readonly Credit credit;
    private readonly Operation<Unit> operation = new();
    private readonly Action runPending;
    private readonly bool response;
    private bool waiting;
    private Exception? failure;
    private PayloadOperations? itemOperations;
    private FrameKind kind;
    private I item = default!;
    private E boundary = default!;
    private FrameKind pendingKind;
    private I pendingItem = default!;
    private E pendingBoundary = default!;

    public ItemWriter(ExchangeEntry entry, StreamType stream, bool response)
        : base(entry)
    {
        this.stream = stream;
        this.response = response;
        credit = new Credit(stream, entry.Store.Settings.Validates);
        runPending = RunPending;
    }

    public bool HasStarted { get; private set; }
    public bool IsPending => operation.IsPending;

    /// <summary>False for a writer that waits for its request to be written or for capacity.</summary>
    public bool IsWaitingForCredit => waiting && !credit.HasCredit;

    public ValueTask StartAsync(E start) => Send(FrameKind.ResponseStart, default!, start);

    public ValueTask WriteAsync(I item) =>
        Send(response ? FrameKind.ResponseItem : FrameKind.MessageItem, item, default!);

    public ValueTask FinishAsync(E end = default!) => Send(FrameKind.MessageEnd, default!, end);

    private ValueTask Send(FrameKind segment, I value, E edge)
    {
        var hub = Entry.Store.Hub;
        if (!hub.IsCurrent)
            return Post(segment, value, edge);
        if (!operation.TryStart())
            return new ValueTask(Task.FromException(Operation<Unit>.CreateOverlap()));
        Begin(segment, value, edge);
        return operation.GetVoidResult(hub);
    }

    private ValueTask Post(FrameKind segment, I value, E edge)
    {
        var hub = Entry.Store.Hub;
        object? source;
        ValueTask task;
        lock (operation.PostSync)
        {
            if (operation.IsPending)
                return new ValueTask(Task.FromException(Operation<Unit>.CreateOverlap()));
            pendingKind = segment;
            pendingItem = value;
            pendingBoundary = edge;
            source = operation.TryBeginPostVoid(hub, runPending, out task);
        }
        if (source != null)
            operation.SubmitPosted(hub, source);
        return task;
    }

    private void RunPending()
    {
        var segment = pendingKind;
        var value = pendingItem;
        var edge = pendingBoundary;
        pendingItem = default!;
        pendingBoundary = default!;
        Begin(segment, value, edge);
    }

    private void Begin(FrameKind segment, I value, E edge)
    {
        if (
            failure != null
            || Entry.IsEnded
            || Entry.Store.IsClosed
            || Entry is Inbound { CanRespond: false }
        )
        {
            operation.Fail(failure ?? ChannelException.CreateChannelEnd(ErrorCode.ClosedChannel));
            return;
        }
        if (
            (segment == FrameKind.ResponseStart && HasStarted)
            || (segment == FrameKind.ResponseItem && !HasStarted && credit.RequiresStart)
        )
        {
            operation.Fail(
                new InvalidOperationException("Start the response exactly once before its items.")
            );
            return;
        }
        kind = segment;
        item = value;
        boundary = edge;
        if (Entry is Outbound call && !call.IsCommitted)
        {
            waiting = true;
            return;
        }
        if (!Entry.CanWrite)
        {
            Clear();
            operation.Fail(
                ChannelException.CreateChannelEnd(
                    Entry.Store.Lifecycle.GetEndReason() ?? ErrorCode.ClosedChannel
                )
            );
            return;
        }
        if (!credit.HasCredit && segment != FrameKind.MessageEnd)
        {
            waiting = true;
            if (response)
                Entry.SuspendForCredit();
            return;
        }
        Submit();
    }

    public void Grant(uint amount)
    {
        credit.Grant(amount);
        if (!waiting || !credit.HasCredit || !Entry.CanWrite)
            return;
        waiting = false;
        if (response)
            Entry.ResumeTimeout();
        if (Entry.CanWrite)
            Submit();
    }

    private bool NeedsStart => response && !HasStarted && kind == FrameKind.ResponseItem;

    protected override void Encode(FrameEncoder encoder)
    {
        var codec = Entry.Store.Settings.Codec;
        if (kind == FrameKind.ResponseStart || NeedsStart)
            codec.WriteSegment(encoder, FrameKind.ResponseStart, Entry.Id, stream.Start, boundary);
        else if (kind == FrameKind.MessageEnd)
        {
            credit.ValidateEnd();
            codec.WriteSegment(encoder, kind, Entry.Id, stream.End, boundary);
        }
        else
        {
            credit.ValidateItem();
            itemOperations ??= codec.GetPayload(stream.Item);
            codec.WriteBoundSegment(encoder, kind, Entry.Id, itemOperations, item);
        }
    }

    public override void Commit()
    {
        var start = NeedsStart;
        if (start || kind == FrameKind.ResponseStart)
            HasStarted = true;
        else if (kind == FrameKind.MessageEnd)
            failure = new InvalidOperationException("The request stream already ended.");
        else
            credit.Consume();
        if (start)
            Submit();
        else
        {
            Clear();
            operation.Complete(default);
        }
        Entry.RecordActivity();
    }

    public void ValidateEnd()
    {
        if (IsPending || (!HasStarted && credit.RequiresStart))
            throw new InvalidOperationException(
                "Complete the response stream writes before returning."
            );
        credit.ValidateEnd();
    }

    private void Clear()
    {
        waiting = false;
        item = default!;
        boundary = default!;
    }

    public override void Fail(Exception error)
    {
        Clear();
        operation.Fail(error);
        if (Entry is Inbound request)
            request.Reject(error, ErrorCode.HandlerFailure);
        else if (error is not ChannelException { Violation: not null })
            ((Outbound)Entry).Cancel(error);
    }

    public void Close(Exception error)
    {
        Withdraw();
        failure = error;
        Clear();
        operation.Fail(error);
    }
}
