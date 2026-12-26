#nullable enable
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Integration;

public sealed class FragmentMark
{
    internal FragmentMark(long position, EndpointDispatch? owner)
    {
        Position = position;
        Owner = owner;
    }

    internal long Position { get; }
    internal EndpointDispatch? Owner { get; }
    internal DispatchEntry? Message { get; set; }
    internal bool IsReleased { get; set; }
}
