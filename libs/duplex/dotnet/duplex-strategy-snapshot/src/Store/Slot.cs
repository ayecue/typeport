#nullable enable
using System;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Snapshots;

internal sealed class Slot
{
    public Slot(Binding binding, uint key, object handle, long position)
    {
        Binding = binding;
        Key = key;
        Handle = handle;
        Position = position;
    }

    public Binding Binding { get; }
    public long Position { get; }
    public bool Visiting { get; set; }
    public uint Key { get; }
    public object Handle { get; private set; }
    public int Bytes { get; private set; }
    public long Expires { get; private set; }
    public bool Eligible { get; set; }
    public int Leaf { get; set; }
    public long Deadline => Math.Min(Expires, Binding.Deadline);

    public PendingUpdate Describe() => new PendingUpdate(Handle, Bytes, Eligible);

    public void Store(object handle, int bytes, long expires)
    {
        Handle = handle;
        Bytes = bytes;
        Expires = expires;
    }
}
