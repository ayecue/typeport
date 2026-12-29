#nullable enable
using System;
using System.Collections.Generic;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ItemWriter<I, E> : WriteWork, IStreamWriter<I, E>, IResponseWriter<E, I>
{
    private readonly StreamType stream;
    private readonly Credit credit;
    private readonly Operation<Unit> operation = new();
    private readonly Action runPending;
    private readonly Action runPendingBatch;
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
    private IEnumerable<I>? pendingBatch;
    private IEnumerator<I>? batchEnumerator;
    private bool hasBufferedItem;
    private I bufferedItem = default!;
    private int batchWritten;
    private Exception? batchDeferredError;

    public ItemWriter(ExchangeEntry entry, StreamType stream, bool response)
        : base(entry)
    {
        this.stream = stream;
        this.response = response;
        credit = new Credit(stream, entry.Store.Settings.Validates);
        runPending = RunPending;
        runPendingBatch = RunPendingBatch;
    }

    public bool HasStarted { get; private set; }
    public bool IsPending => operation.IsPending;

    /// <summary>False for a writer that waits for its request to be written or for capacity.</summary>
    public bool IsWaitingForCredit => waiting && !credit.HasCredit;

    public ValueTask StartAsync(E start) => Send(FrameKind.ResponseStart, default!, start);

    public ValueTask WriteAsync(I item) =>
        Send(response ? FrameKind.ResponseItem : FrameKind.MessageItem, item, default!);

    public ValueTask WriteAllAsync(IEnumerable<I> items)
    {
        if (items == null)
            throw new ArgumentNullException(nameof(items));
        if (!Entry.Store.Settings.Codec.IsBinary || Entry.Store.Session?.Migration != null)
            return WriteAllSlowAsync(items);
        var hub = Entry.Store.Hub;
        if (!hub.IsCurrent)
            return PostBatch(items);
        if (!operation.TryStart())
            return new ValueTask(Task.FromException(Operation<Unit>.CreateOverlap()));
        BeginBatch(items);
        return operation.GetVoidResult(hub);
    }

    private async ValueTask WriteAllSlowAsync(IEnumerable<I> items)
    {
        foreach (var value in items)
            await WriteAsync(value).ConfigureAwait(false);
    }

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
            operation.PostToHub(hub, source);
        return task;
    }

    private ValueTask PostBatch(IEnumerable<I> items)
    {
        var hub = Entry.Store.Hub;
        object? source;
        ValueTask task;
        lock (operation.PostSync)
        {
            if (operation.IsPending)
                return new ValueTask(Task.FromException(Operation<Unit>.CreateOverlap()));
            pendingBatch = items;
            source = operation.TryBeginPostVoid(hub, runPendingBatch, out task);
        }
        if (source != null)
            operation.PostToHub(hub, source);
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

    private void RunPendingBatch()
    {
        var items = pendingBatch!;
        pendingBatch = null;
        BeginBatch(items);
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

    private void BeginBatch(IEnumerable<I> items)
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
        if (response && !HasStarted && credit.RequiresStart)
        {
            operation.Fail(
                new InvalidOperationException("Start the response exactly once before its items.")
            );
            return;
        }
        IEnumerator<I> enumerator;
        try
        {
            enumerator = items.GetEnumerator();
            if (!enumerator.MoveNext())
            {
                enumerator.Dispose();
                operation.Complete(default);
                return;
            }
            bufferedItem = enumerator.Current;
            hasBufferedItem = true;
        }
        catch (Exception error)
        {
            operation.Fail(error);
            return;
        }
        kind = response ? FrameKind.ResponseItem : FrameKind.MessageItem;
        batchEnumerator = enumerator;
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
        if (!credit.HasCredit)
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

    private bool PacksItems =>
        Entry.Store.Session is { } session && (session.Core.Major >= 2 || session.Core.Minor >= 1);

    protected override void Encode(FrameEncoder encoder)
    {
        if (Entry.Store.Session?.Migration is { } migration)
        {
            var olderCodec = Entry.Store.Session.OlderCodec!;
            var olderType = migration.ResolveOlderType(Entry.Type);
            if (kind == FrameKind.ResponseStart || NeedsStart)
            {
                var converted = migration.ConvertOutboundSegment(
                    FrameKind.ResponseStart,
                    Entry.Type,
                    boundary
                );
                olderCodec.WriteSegment(
                    encoder,
                    FrameKind.ResponseStart,
                    Entry.Id,
                    olderType.Exchange?.ResponseStream?.Start,
                    converted
                );
            }
            else if (kind == FrameKind.MessageEnd)
            {
                credit.ValidateEnd();
                var converted = migration.ConvertOutboundSegment(kind, Entry.Type, boundary);
                olderCodec.WriteSegment(
                    encoder,
                    kind,
                    Entry.Id,
                    olderType.Exchange?.RequestStream?.End,
                    converted
                );
            }
            else
            {
                credit.ValidateItem();
                var converted = migration.ConvertOutboundSegment(kind, Entry.Type, item);
                var olderItem = response
                    ? olderType.Exchange?.ResponseStream?.Item
                    : olderType.Exchange?.RequestStream?.Item;
                if (PacksItems && encoder is OutboxEncoder outbox)
                    olderCodec.WriteStreamItem(outbox, kind, Entry.Id, olderItem, converted);
                else
                    olderCodec.WriteSegment(encoder, kind, Entry.Id, olderItem, converted);
            }
            return;
        }

        var codec = Entry.Store.Settings.Codec;
        if (kind == FrameKind.ResponseStart || NeedsStart)
            codec.WriteSegment(encoder, FrameKind.ResponseStart, Entry.Id, stream.Start, boundary);
        else if (kind == FrameKind.MessageEnd)
        {
            credit.ValidateEnd();
            codec.WriteSegment(encoder, kind, Entry.Id, stream.End, boundary);
        }
        else if (batchEnumerator != null)
            EncodeBatch(encoder, codec);
        else
        {
            credit.ValidateItem();
            itemOperations ??= codec.GetPayload(stream.Item);
            if (PacksItems && encoder is OutboxEncoder outbox)
                codec.WriteBoundStreamItem(outbox, kind, Entry.Id, itemOperations, item);
            else
                codec.WriteBoundSegment(encoder, kind, Entry.Id, itemOperations, item);
        }
    }

    private void EncodeBatch(FrameEncoder encoder, ChannelCodec codec)
    {
        itemOperations ??= codec.GetPayload(stream.Item);
        if (!PacksItems)
        {
            credit.ValidateItem();
            codec.WriteBoundSegment(encoder, kind, Entry.Id, itemOperations, bufferedItem);
            batchWritten = 1;
            batchDeferredError = null;
            hasBufferedItem = false;
            bufferedItem = default!;
            return;
        }
        var maxCount = (int)Math.Min(credit.Available, ushort.MaxValue);
        var state = new BatchEncodeState(this, codec, itemOperations);
        batchWritten = encoder.WritePackedItems(
            kind,
            Entry.Id,
            maxCount,
            Entry.Store.Settings.MaxMessage,
            state,
            static (encodeState, writer) => encodeState.WriteNext(writer),
            static encodeState => encodeState.Accept(),
            out batchDeferredError
        );
    }

    private sealed class BatchEncodeState(
        ItemWriter<I, E> owner,
        ChannelCodec codec,
        PayloadOperations operations
    )
    {
        private ulong offset;

        public bool WriteNext(BinaryWriter writer)
        {
            if (!owner.hasBufferedItem)
            {
                if (!owner.batchEnumerator!.MoveNext())
                    return false;
                owner.bufferedItem = owner.batchEnumerator.Current;
                owner.hasBufferedItem = true;
            }
            if (owner.response)
                owner.Entry.RecordActivity();
            owner.credit.ValidateItem(offset);
            codec.EncodeBoundPayload(operations, owner.bufferedItem, writer);
            return true;
        }

        public void Accept()
        {
            owner.hasBufferedItem = false;
            owner.bufferedItem = default!;
            offset++;
        }
    }

    public override void Commit()
    {
        var start = NeedsStart;
        if (start || kind == FrameKind.ResponseStart)
            HasStarted = true;
        else if (kind == FrameKind.MessageEnd)
            failure = new InvalidOperationException("The request stream already ended.");
        else if (batchEnumerator != null)
        {
            credit.Consume((uint)batchWritten);
            var deferred = batchDeferredError;
            batchWritten = 0;
            batchDeferredError = null;
            Entry.RecordActivity();
            if (deferred != null)
            {
                Fail(ChannelException.ConvertError(deferred));
                return;
            }
            if (!hasBufferedItem)
            {
                try
                {
                    if (batchEnumerator.MoveNext())
                    {
                        bufferedItem = batchEnumerator.Current;
                        hasBufferedItem = true;
                    }
                }
                catch (Exception error)
                {
                    Fail(ChannelException.ConvertError(error));
                    return;
                }
            }
            if (!hasBufferedItem)
            {
                Clear();
                operation.Complete(default);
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
            if (!credit.HasCredit)
            {
                waiting = true;
                if (response)
                    Entry.SuspendForCredit();
                return;
            }
            Submit();
            return;
        }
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
        hasBufferedItem = false;
        bufferedItem = default!;
        batchWritten = 0;
        batchDeferredError = null;
        var enumerator = batchEnumerator;
        batchEnumerator = null;
        enumerator?.Dispose();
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
