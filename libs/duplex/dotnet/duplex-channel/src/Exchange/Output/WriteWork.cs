#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal abstract class WriteWork
{
    private byte[]? prepared;

    protected WriteWork(ExchangeEntry entry)
    {
        Entry = entry;
        Node = new LinkedListNode<WriteWork>(this);
    }

    public ExchangeEntry Entry { get; }
    public LinkedListNode<WriteWork> Node { get; }
    public virtual bool IsBuilder => false;
    protected abstract void Encode(FrameEncoder encoder);
    public abstract void Commit();
    public abstract void Fail(Exception error);

    public void Submit() => Entry.Store.Writes.Add(this);

    // A custom codec can consume the available capacity. Retain its one successful
    // conversion until the outbox accepts it; binary payloads write straight into the outbox.
    public bool TryEncode(FrameEncoder encoder, ChannelSettings settings)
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
        if (Node.List != null)
            prepared = bytes;
    }

    public void Withdraw()
    {
        prepared = null;
        Node.List?.Remove(Node);
    }
}
