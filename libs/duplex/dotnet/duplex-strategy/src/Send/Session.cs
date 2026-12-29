#nullable enable
namespace Typeport.Duplex.Strategy;

/// <summary>The protocol version that both peers accepted for a connection.</summary>
public readonly struct SendSession
{
    public SendSession(ushort major, ushort minor)
    {
        Major = major;
        Minor = minor;
    }

    public ushort Major { get; }

    public ushort Minor { get; }
}
