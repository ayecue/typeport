#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal abstract class WriteWork
{
    private byte[]? prepared;

    protected WriteWork(ExchangeEntry entry) => Entry = entry;

    public ExchangeEntry Entry { get; }
    public LinkedListNode<WriteWork>? QueueNode { get; private set; }
    public virtual bool IsBuilder => false;
    protected abstract void Encode(FrameEncoder encoder);
    public abstract void Commit();
    public abstract void Fail(Exception error);

    public void Submit() => Entry.Store.Writes.Add(this);

    public void AppendTo(LinkedList<WriteWork> waiters) =>
        waiters.AddLast(QueueNode ??= new LinkedListNode<WriteWork>(this));

    // A custom codec can consume the available capacity. Reuse its successful
    // conversion so a capacity retry cannot repeat the codec's side effects.
    public bool TryEncode(OutboxEncoder encoder, ChannelSettings settings)
    {
        if (prepared != null)
        {
            encoder.WritePrepared(prepared);
            return true;
        }
        var limit = settings.GetBodyLimit(Entry.Type);
        if (IsBuilder || settings.Codec.IsBinary)
        {
            encoder.Validate(settings.Validates, limit);
            Encode(encoder);
            return true;
        }
        Prepare(settings, limit);
        return false;
    }

    private void Prepare(ChannelSettings settings, long limit)
    {
        var bytes =
            BinaryWriter.EncodeBounded(
                (int)Math.Min(int.MaxValue, settings.MaxMessage),
                writer =>
                {
                    var temporary = new FrameEncoder(writer)
                    {
                        Minor = Entry.Store.Session!.Protocol.Minor,
                    };
                    temporary.Validate(settings.Validates, limit);
                    Encode(temporary);
                }
            ) ?? throw ChannelException.CreateRejection(ErrorCode.Overload);
        if (Entry.Store.Writes.IsHead(this))
            prepared = bytes;
    }

    public void Withdraw()
    {
        prepared = null;
        Entry.Store.Writes.Remove(this);
    }
}
