namespace Typeport.Duplex;

/// <summary>Sets the default receive window when neither the channel nor its protocol specifies one.</summary>
public interface IStreamWindow : IDriver
{
    uint StreamWindow { get; }
}
