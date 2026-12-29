#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class Obligation
{
    private readonly ExchangeEntry entry;
    private readonly FrameKind kind;
    private readonly LinkedListNode<Obligation> node;
    private uint count;

    public Obligation(ExchangeEntry entry, FrameKind kind)
    {
        this.entry = entry;
        this.kind = kind;
        node = new LinkedListNode<Obligation>(this);
    }

    public void Request(uint additional = 0)
    {
        if (!entry.Store.IsWritable)
            return;
        count += additional;
        if (node.List == null)
            entry.Store.Sender.Defer(entry.Store.Session!, node, kind == FrameKind.Cancel);
    }

    public void Discard()
    {
        node.List?.Remove(node);
        count = 0;
    }

    public void Encode(FrameEncoder encoder)
    {
        if (kind == FrameKind.Cancel)
            encoder.WriteCancel(entry.Id);
        else
            encoder.WriteCredit(kind, entry.Id, count);
        Discard();
    }
}
