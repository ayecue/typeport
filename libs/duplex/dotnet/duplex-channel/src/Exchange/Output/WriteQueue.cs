#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Channel;

// Each writer contributes at most one operation. Operations without credit do
// not compete for capacity. A builder occupies the same exclusive transaction
// as an encoder, but releases it without committing bytes.
internal sealed class WriteQueue
{
    private readonly ExchangeStore store;
    private readonly LinkedList<WriteWork> waiters = new();

    // An uncontended writer never needs a list node.
    private WriteWork? head;
    private bool draining;

    public WriteQueue(ExchangeStore store) => this.store = store;

    public bool HasPending => head != null;

    public bool IsHead(WriteWork work) => head == work;

    public void Add(WriteWork work)
    {
        if (work.Entry.Store.Writes != this)
            throw new InvalidOperationException("The write belongs to another queue.");
        if (head == null)
            head = work;
        else if (head == work)
            throw new InvalidOperationException("The write is already queued.");
        else
            work.AppendTo(waiters);

        if (!draining && store.Session is ActiveSession session && store.IsWritable)
            store.Sender.DrainQueue(store.Lifecycle, session);
    }

    public void Remove(WriteWork work)
    {
        if (head != work)
        {
            if (work.QueueNode is { } node && node.List == waiters)
                waiters.Remove(node);
            return;
        }
        head = waiters.First?.Value;
        if (head != null)
            waiters.RemoveFirst();
    }

    public void Resume(FrameOutput output)
    {
        if (draining)
            return;
        draining = true;
        try
        {
            var session = store.Session!;
            var settings = store.Settings;
            while (head != null && store.IsWritable && !store.Sender.HasEarlierOutput)
            {
                var work = head;
                if (
                    !output.TryBegin(
                        session.Connection,
                        session.Protocol.Minor,
                        settings.MaxMessage,
                        out var frame
                    )
                )
                    return;
                using (frame)
                {
                    if (store.Sender.HasEarlierOutput || !store.IsWritable)
                        return;
                    if (head != work)
                        continue;
                    if (!work.Entry.CanWrite)
                    {
                        work.Withdraw();
                        continue;
                    }
                    try
                    {
                        if (work.IsBuilder)
                            frame.AcceptBuilder();
                        if (!work.TryEncode(frame.Encoder, settings) || head != work)
                            continue;
                        if (!work.Entry.CanWrite)
                        {
                            work.Withdraw();
                            continue;
                        }
                        if (!work.IsBuilder)
                            frame.CommitStorage();
                    }
                    catch (Exception error)
                    {
                        frame.Dispose();
                        if (head == work)
                        {
                            work.Withdraw();
                            var failure = ChannelException.ConvertError(error);
                            // A builder runs application code, which can throw its own rejection.
                            if (!work.IsBuilder && failure is ChannelException overload)
                                store.Lifecycle.Monitor?.CountOverload(overload);
                            work.Fail(failure);
                        }
                        continue;
                    }
                    work.Withdraw();
                    if (work.IsBuilder)
                        frame.Dispose();
                    work.Commit();
                    if (!work.IsBuilder)
                        frame.ScheduleFlush();
                }
            }
        }
        finally
        {
            draining = false;
        }
    }
}
