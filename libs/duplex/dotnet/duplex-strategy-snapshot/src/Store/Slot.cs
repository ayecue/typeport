#nullable enable
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Snapshots;

internal sealed class Slot
{
    public Slot(Binding binding, uint key, object handle)
    {
        Binding = binding;
        Key = key;
        Handle = handle;
    }

    public Binding Binding { get; }
    public uint Key { get; }
    public object Handle { get; private set; }
    public int Bytes { get; private set; }
    public long Expires { get; private set; }
    public bool Eligible { get; set; }

    public PendingUpdate Describe() => new PendingUpdate(Handle, Bytes, Eligible);

    public void Store(object handle, int bytes, long expires)
    {
        Handle = handle;
        Bytes = bytes;
        Expires = expires;
    }
}
