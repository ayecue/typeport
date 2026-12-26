#nullable enable
namespace Typeport.Duplex.Strategy;

/// <summary>How a body encoded before the connection was accepted reaches the accepted version.</summary>
public enum PendingEncoding
{
    Unavailable,
    Copy,
    Encode,
}
