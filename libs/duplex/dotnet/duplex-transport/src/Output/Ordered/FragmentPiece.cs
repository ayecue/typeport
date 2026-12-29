#nullable enable
namespace Typeport.Duplex.Internal.Network;

internal enum FragmentPiece
{
    None,
    Continuation,
    LastPiece,
}
